#include <QApplication>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLineEdit>
#include <QLocalServer>
#include <QLocalSocket>
#include <QLockFile>
#include <QMainWindow>
#include <QMouseEvent>
#include <QPointer>
#include <QRandomGenerator>
#include <QShortcut>
#include <QStackedLayout>
#include <QStackedWidget>
#include <QTabBar>
#include <QTabWidget>
#include <QTimer>
#include <QToolBar>
#include <QWebEngineProfile>
#include <QWebEngineView>

extern "C" {
uint64_t new_task(void *);
bool agent_controls(void *, uint64_t);
bool transfer(void *, uint64_t, bool);
void forget(void *, uint64_t);
}

static void reply(QPointer<QLocalSocket> s, QJsonValue result = {},
                  QString error = {}) {
  if (!s || s->state() != QLocalSocket::ConnectedState)
    return;
  s->write(QJsonDocument(QJsonObject{{"result", result}, {"error", error}})
               .toJson(QJsonDocument::Compact) +
           "\n");
  s->disconnectFromServer();
}

static void waitForFrame(QPointer<QWebEngineView> view,
                         QPointer<QLocalSocket> socket, int remaining) {
  if (!view)
    return reply(socket, {}, "Tab closed");
  view->page()->runJavaScript(
      "if (!globalThis.ready) {globalThis.ready = 1; requestAnimationFrame(() "
      "=> requestAnimationFrame(() => globalThis.ready = 2))} globalThis.ready",
      1, [view, socket, remaining](const QVariant &result) {
        if (!view)
          return reply(socket, {}, "Tab closed");
        if (result.toInt() == 2 || !remaining || !socket) {
          view->setProperty("pending", false);
          return reply(socket, true,
                       result.toInt() == 2 ? "" : "Frame timed out");
        }
        QTimer::singleShot(10, view,
                           [=] { waitForFrame(view, socket, remaining - 1); });
      });
}

extern "C" int window(void *tasks, const char *profileName,
                      const char *socketName, const char *start) {
  int argc = 1;
  char name[] = "omaspaces";
  char *args[] = {name, nullptr};
  QApplication app(argc, args);
  app.setApplicationName("OmaSpaces");
  const QString socket = QString::fromUtf8(socketName);
  QLockFile lock(socket + ".lock");
  if (!lock.tryLock()) {
    qWarning("Profile already open");
    return 2;
  }
  QLocalServer server;
  QLocalServer::removeServer(socket);
  if (!server.listen(socket)) {
    qWarning() << server.errorString();
    return 3;
  }
  QWebEngineProfile profile(QString::fromUtf8(profileName));
  QHash<qint64, QWebEngineView *> pages;
  const auto epoch = qint64(QRandomGenerator::global()->generate()) << 20;
  QMainWindow win;
  win.setWindowTitle(QString("OmaSpaces · %1").arg(profileName));
  win.resize(1150, 760);
  auto tabs = new QTabWidget;
  win.setCentralWidget(tabs);
  auto stack = tabs->findChild<QStackedWidget *>();
  qobject_cast<QStackedLayout *>(stack->layout())
      ->setStackingMode(QStackedLayout::StackAll);
  tabs->setTabsClosable(true);
  tabs->setMovable(true);
  tabs->setDocumentMode(true);
  auto bar = win.addToolBar("Navigation");
  bar->setMovable(false);
  win.setStyleSheet("QToolBar { padding: 6px; spacing: 5px; border: 0 }"
                    "QToolButton { padding: 6px 10px; border-radius: 6px }"
                    "QToolButton:hover { background: palette(midlight) }"
                    "QLineEdit { padding: 6px 12px; border: 1px solid "
                    "palette(mid); border-radius: 10px }"
                    "QTabBar::tab { padding: 8px 14px }");
  auto current = [&]() {
    return qobject_cast<QWebEngineView *>(tabs->currentWidget());
  };
  auto back = bar->addAction("←");
  auto forward = bar->addAction("→");
  auto reload = bar->addAction("Reload");
  auto address = new QLineEdit;
  address->setPlaceholderText("Enter URL");
  address->setClearButtonEnabled(true);
  bar->addWidget(address);
  auto add = bar->addAction("+");
  add->setShortcut(QKeySequence::AddTab);
  auto control = bar->addAction("Return to agent");
  control->setShortcut(QKeySequence("Ctrl+Shift+R"));
  auto sync = [&]() {
    auto view = current();
    if (!view)
      return;
    auto id = pages.key(view);
    bool busy = id && agent_controls(tasks, id);
    address->setText(view->url().toDisplayString());
    for (auto a : {back, forward, reload})
      a->setEnabled(!busy);
    address->setReadOnly(busy);
    control->setVisible(id != 0);
    control->setText(busy ? "Take control" : "Return to agent");
    view->setEnabled(!busy);
    if (id)
      tabs->tabBar()->setTabTextColor(
          tabs->currentIndex(),
          busy ? QColor("#488ad4") : win.palette().color(QPalette::WindowText));
  };
  QObject::connect(tabs, &QTabWidget::currentChanged, &win, sync);
  QObject::connect(control, &QAction::triggered, &win, [&]() {
    auto id = pages.key(current());
    if (id && !current()->property("pending").toBool()) {
      transfer(tasks, id, !agent_controls(tasks, id));
      sync();
    }
  });
  auto open = [&](qint64 id, QString title) {
    auto view = new QWebEngineView(&profile, tabs);
    if (id) {
      pages.insert(id, view);
      view->setEnabled(false);
    }
    QObject::connect(view, &QWebEngineView::titleChanged, &win,
                     [=](const QString &text) {
                       if (!text.isEmpty())
                         tabs->setTabText(tabs->indexOf(view), text.left(35));
                     });
    QObject::connect(view, &QWebEngineView::urlChanged, &win, [&, view]() {
      if (view == current())
        address->setText(view->url().toDisplayString());
    });
    int index = tabs->addTab(view, title);
    if (!id)
      tabs->setCurrentIndex(index);
    else
      tabs->tabBar()->setTabTextColor(index, QColor("#488ad4"));
    return view;
  };
  QObject::connect(add, &QAction::triggered, &win, [&]() {
    open(0, "New tab");
    address->setFocus();
  });
  QObject::connect(address, &QLineEdit::returnPressed, &win, [&]() {
    if (current()->isEnabled())
      current()->load(QUrl::fromUserInput(address->text()));
  });
  QObject::connect(back, &QAction::triggered, &win,
                   [&]() { current()->back(); });
  QObject::connect(forward, &QAction::triggered, &win,
                   [&]() { current()->forward(); });
  QObject::connect(reload, &QAction::triggered, &win,
                   [&]() { current()->reload(); });
  QObject::connect(new QShortcut(QKeySequence("Ctrl+L"), &win),
                   &QShortcut::activated, &win, [&]() {
                     address->setFocus();
                     address->selectAll();
                   });
  auto closeTab = [&](int i) {
    auto view = qobject_cast<QWebEngineView *>(tabs->widget(i));
    auto id = pages.key(view);
    if (id) {
      pages.remove(id);
      forget(tasks, id);
    }
    tabs->removeTab(i);
    view->deleteLater();
    if (!tabs->count())
      win.close();
  };
  QObject::connect(tabs, &QTabWidget::tabCloseRequested, &win, closeTab);
  QObject::connect(new QShortcut(QKeySequence("Ctrl+W"), &win),
                   &QShortcut::activated, &win,
                   [&]() { closeTab(tabs->currentIndex()); });
  auto request = [&](QLocalSocket *client, QJsonObject msg) {
    QPointer<QLocalSocket> s(client);
    auto op = msg["op"].toString();
    if (op == "create") {
      qint64 id = new_task(tasks);
      open(id, msg["name"].toString());
      return reply(s, epoch + id);
    }
    qint64 id = msg["id"].toInteger() - epoch;
    QPointer<QWebEngineView> view = pages.value(id);
    if (!view)
      return reply(s, {}, "Task closed or unknown");
    bool agent = agent_controls(tasks, id);
    if (op == "control")
      return reply(s, agent);
    if (!agent)
      return reply(s, {}, "Human has control");
    if (view->property("pending").toBool())
      return reply(s, {}, "Page busy");
    if (op == "handoff") {
      transfer(tasks, id, false);
      tabs->setCurrentWidget(view);
      sync();
      return reply(s, true);
    }
    if (op == "finish") {
      closeTab(tabs->indexOf(view));
      return reply(s, true);
    }
    auto arg = msg["arg"].toString();
    if (op == "goto") {
      view->setProperty("pending", true);
      QObject::connect(
          view, &QWebEngineView::loadFinished, view,
          [view, s](bool ok) {
            if (ok)
              return waitForFrame(view, s, 300);
            view->setProperty("pending", false);
            reply(s, false, "Navigation failed");
          },
          Qt::SingleShotConnection);
      view->load(QUrl(arg));
      return;
    }
    QString script;
    if (op == "snapshot")
      script = "document.body?.innerText";
    else if (op == "click") {
      auto str = QJsonDocument(QJsonArray{arg}).toJson(QJsonDocument::Compact);
      script =
          "(()=>{const e=document.querySelector(" + str +
          "[0]);if(!e)return null;e.scrollIntoView({block:'center'});const "
          "r=e.getBoundingClientRect();return "
          "[r.x+r.width/2,r.y+r.height/2]})()";
    } else
      return reply(s, {}, "Unknown operation");
    view->setProperty("pending", true);
    view->page()->runJavaScript(script, [view, s, op](const QVariant &value) {
      if (!view || !value.isValid()) {
        if (view)
          view->setProperty("pending", false);
        return reply(s, {}, "No matching element or document");
      }
      view->setProperty("pending", false);
      if (op == "snapshot")
        return reply(s, value.toString());
      auto coords = value.toList();
      auto target = view->focusProxy();
      if (!target || coords.size() != 2)
        return reply(s, {}, "No click target");
      view->setEnabled(true);
      QPointF pos(coords[0].toDouble(), coords[1].toDouble());
      for (auto kind : {QEvent::MouseButtonPress, QEvent::MouseButtonRelease}) {
        QMouseEvent ev(kind, pos, target->mapToGlobal(pos), Qt::LeftButton,
                       kind == QEvent::MouseButtonPress ? Qt::LeftButton
                                                        : Qt::NoButton,
                       Qt::NoModifier);
        QApplication::sendEvent(target, &ev);
      }
      view->setEnabled(false);
      reply(s, true);
    });
  };
  QObject::connect(&server, &QLocalServer::newConnection, &win, [&]() {
    while (auto s = server.nextPendingConnection()) {
      QObject::connect(s, &QLocalSocket::disconnected, s,
                       &QObject::deleteLater);
      QObject::connect(s, &QLocalSocket::readyRead, s, [&, s]() {
        if (s->canReadLine())
          request(s, QJsonDocument::fromJson(s->readLine()).object());
      });
    }
  });
  auto first = open(0, "New tab");
  if (QString::fromUtf8(start) != "about:blank")
    first->load(QUrl::fromUserInput(QString::fromUtf8(start)));
  else {
    first->setHtml(
        R"(<style>body{background:#121923;color:#e5edf8;font:18px system-ui;margin:16vh 14vw}small{color:#8ac8ff;letter-spacing:3px}h1{font-size:52px;margin:12px 0}p{color:#b4c3d6;line-height:1.6}</style><small>OMASPACES</small><h1>New tab</h1><p>Press Ctrl+L to enter a web address or Ctrl+T to open a tab.<br>Agent tabs appear in blue. Select a tab to take control.</p>)",
        QUrl("about:blank"));
    address->setFocus();
  }
  win.show();
  return app.exec();
}
