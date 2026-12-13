#include "backend.h"
#include "importview.h"
#include "theme.h"
#include "translator.h"

#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQuickItem>
#include <QQuickStyle>
#include <QQuickWindow>
#include <QTemporaryDir>
#include <QTest>

namespace {
class TestPicker final : public FilePicker {
public:
    void open(Kind kind) override { requested = kind; }
    void cancel() override { ++cancelCount; }
    std::optional<Kind> requested;
    int cancelCount = 0;
};

bool writeFile(const QString &path, const QByteArray &data) {
    QFile f(path);
    return f.open(QIODevice::WriteOnly) && f.write(data) == data.size();
}
QQuickItem *control(QQuickItem *root, const QString &name) {
    if (root->objectName() == name) return root;
    for (QQuickItem *child : root->childItems())
        if (auto *found = control(child, name)) return found;
    return nullptr;
}
QString defaultGuide(const QByteArray &language) {
    if (language == "pl") return QStringLiteral("Hasła nigdy nie są importowane.");
    if (language == "da") return QStringLiteral("Adgangskoder importeres aldrig.");
    return QStringLiteral("Passwords are never imported.");
}
QString sessionsGuide(const QByteArray &language) {
    if (language == "pl") return QStringLiteral("Agenci z tego profilu będą zalogowani jako Ty.");
    if (language == "da") return QStringLiteral("Agenter, der bruger denne profil, er logget ind som dig.");
    return QStringLiteral("Agents on this profile will be signed in as you.");
}
}

class ImportTests : public QObject {
    Q_OBJECT

private slots:
    void initTestCase() { QQuickStyle::setStyle("Material"); }

    void importFromSettings_data() {
        QTest::addColumn<QSize>("size");
        QTest::addColumn<QByteArray>("language");
        QTest::addColumn<QByteArray>("categories");
        QTest::addColumn<bool>("files");
        QTest::newRow("pl-small") << QSize(410, 420) << QByteArray("pl") << QByteArray("emailHint") << false;
        QTest::newRow("pl-normal") << QSize(460, 496) << QByteArray("pl") << QByteArray("bookmarks,extensions,emailHint") << false;
        QTest::newRow("pl-sessions") << QSize(410, 420) << QByteArray("pl") << QByteArray("cookies") << false;
        QTest::newRow("en-small") << QSize(410, 420) << QByteArray("en") << QByteArray("bookmarks,extensions") << false;
        QTest::newRow("da-small") << QSize(410, 420) << QByteArray("da") << QByteArray("history,emailHint") << false;
        QTest::newRow("da-sessions") << QSize(460, 496) << QByteArray("da") << QByteArray("bookmarks,history,cookies") << false;
        QTest::newRow("pl-files-small") << QSize(410, 420) << QByteArray("pl") << QByteArray("bookmarks,history") << true;
        QTest::newRow("pl-files") << QSize(460, 496) << QByteArray("pl") << QByteArray("bookmarks") << true;
        QTest::newRow("en-files") << QSize(410, 420) << QByteArray("en") << QByteArray("history") << true;
        QTest::newRow("da-files") << QSize(410, 420) << QByteArray("da") << QByteArray("bookmarks,history") << true;
    }

    void importFromSettings() {
        QFETCH(QSize, size);
        QFETCH(QByteArray, language);
        QFETCH(QByteArray, categories);
        QFETCH(bool, files);
        const bool failedScan = files && language == "en";
        const bool withHint = categories.contains("emailHint");
        const bool withSessions = categories.contains("cookies");
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const auto command = dir.filePath("omaspaces");
        QVERIFY(writeFile(dir.filePath("language"), language));
        if (failedScan) QVERIFY(writeFile(dir.filePath("scan-error"), ""));
        QVERIFY(writeFile(command, R"sh(#!/bin/sh
cd "$(dirname "$0")" || exit 1
case "$1" in
list) echo '{"profiles":[{"id":"work","name":"Work"}],"spaces":[],"defaultProfile":"work"}';;
import-sources)
  if [ -f scan-error ]; then echo "private path" >&2; exit 1; fi
  echo '[
  {"browser":"Chrome","name":"Dom","id":"chrome:Default","bookmarks":true,"history":true,"extensions":true,"emailHint":true,"cookies":true},
  {"browser":"Edge","name":"Office","id":"edge:Profile 1","bookmarks":false,"history":true,"extensions":false,"emailHint":false,"cookies":false},
  {"browser":"Chrome","name":"Dom","id":"chrome:Profile 2","bookmarks":false,"history":false,"extensions":true}
]';;
import-files)
  printf '%s\n' "$@" > arguments
  if [ ! -f approved ]; then echo "Authorization declined" >&2; exit 1; fi
  bookmarks=0 history=0 skipped=0
  if [ -n "$3" ]; then bookmarks=23; fi
  if [ -n "$4" ]; then history=97; skipped=3; fi
  printf '{"id":"demo","name":"Demo","bookmarks":%s,"history":%s,"skipped":%s}\n' "$bookmarks" "$history" "$skipped";;
import-profile)
  printf '%s\n' "$@" > arguments
  if [ ! -f approved ]; then echo "Authorization declined" >&2; exit 1; fi
  categories=$4
  count() { case ",$categories," in *",$1,"*) echo 1;; *) echo 0;; esac; }
  printf '{"id":"demo","name":"Demo","bookmarks":%s,"history":%s,"extensions":%s,"emailHint":%s,"cookies":%s}\n' \
      "$(count bookmarks)" "$(count history)" "$(count extensions)" "$(count emailHint)" "$(count cookies)";;
*) exit 7;;
esac
)sh"));
        QVERIFY(QFile::setPermissions(command, QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner));
        Backend backend(command, dir.filePath("marker"));
        TestPicker picker;
        ImportView importer(command, nullptr, &picker);
        Translator trPanel(dir.filePath("language"));
        QCoreApplication::installTranslator(&trPanel);
        Theme theme(dir.path(), nullptr, "/usr/bin/false", dir.filePath("events"));
        QQmlApplicationEngine engine;
        QStringList warnings;
        connect(&engine, &QQmlEngine::warnings, &engine, [&warnings](const QList<QQmlError> &errors) {
            for (const auto &error : errors) warnings << error.toString();
        });
        engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        engine.rootContext()->setContextProperty("translator", &trPanel);
        engine.rootContext()->setContextProperty("profileImport", &importer);
        engine.load(QUrl("qrc:/Main.qml"));
        QVERIFY(!engine.rootObjects().isEmpty());
        auto *window = qobject_cast<QQuickWindow *>(engine.rootObjects().first());
        QVERIFY(window && QTest::qWaitForWindowExposed(window));
        QTRY_VERIFY(backend.loaded());
        window->resize(size);
        QVERIFY(QMetaObject::invokeMethod(window, "requestSettings"));
        auto find = [window](const char *name) { return control(window->contentItem(), name); };
        // Whether an item lies whole inside the dialog's scrolling content area.
        auto unclipped = [find](QQuickItem *item) {
            auto *viewport = find("importScroll");
            const QRectF inner = item->mapRectToScene(item->boundingRect());
            const QRectF outer = viewport->mapRectToScene(viewport->boundingRect());
            return inner.top() >= outer.top() - 0.5 && inner.bottom() <= outer.bottom() + 0.5;
        };
        auto click = [window](QQuickItem *item) {
            QVERIFY(!window->grabWindow().isNull());
            QTest::mouseClick(window, Qt::LeftButton, {}, item->mapToScene(item->boundingRect().center()).toPoint());
        };
        auto screenshot = [window](const QString &stage) {
            const auto file = qEnvironmentVariable("OMASPACES_IMPORT_SHOT");
            if (file.isEmpty()) return;
            QTest::qWait(300);
            const auto output = QTest::currentDataTag() == QByteArray("pl-small") && stage == "choices"
                ? file : QStringLiteral("%1-%2-%3.png").arg(file, QTest::currentDataTag(), stage);
            QVERIFY(window->grabWindow().save(output));
        };
        QTRY_VERIFY(find("importButton") && find("importButton")->isVisible());
        click(find("importButton"));
        QTRY_VERIFY(find("importFilesMode") && find("importSubmit"));
        auto *submit = find("importSubmit");
        if (files) {
            if (failedScan) QTRY_COMPARE(importer.error(), "Import failed");
            else QTRY_COMPARE(importer.sources().size(), 3);
            QVERIFY(!window->grabWindow().isNull());
            click(find("importFilesMode"));
            QTRY_VERIFY(importer.fileMode());
            QVERIFY(importer.error().isEmpty());
            QVERIFY(!submit->isEnabled());
            QVERIFY(!find("browserSource")->isVisible());
            auto *name = find("fileProfileName");
            auto *bookmarks = find("bookmarksFileButton");
            auto *history = find("historyFileButton");
            QVERIFY(name && bookmarks && history);
            QVERIFY(name->property("text").toString().isEmpty());
            screenshot("empty");
            const QString html = dir.filePath(language == "da"
                ? "Zakładki <b> $(echo 1) & długi tytuł pliku ze spacjami.html" : "Zakładki Chrome.html");
            const QString json = dir.filePath("Google Takeout/BrowserHistory.json");
            const bool wantHtml = categories.contains("bookmarks");
            const bool wantJson = categories.contains("history");
            QVERIFY(!window->grabWindow().isNull());
            click(bookmarks);
            QTRY_VERIFY(importer.choosing());
            QCOMPARE(picker.requested.value(), FilePicker::Kind::Bookmarks);
            QVERIFY(!history->isEnabled() && !find("importBrowserMode")->isEnabled());
            emit picker.selected(QUrl::fromLocalFile(html));
            QTRY_COMPARE(bookmarks->property("text").toString(), QFileInfo(html).fileName());
            QVERIFY(!submit->isEnabled());
            click(bookmarks);
            QTRY_VERIFY(importer.choosing());
            emit picker.canceled();
            QCOMPARE(importer.bookmarksFile(), QFileInfo(html).fileName());
            QVERIFY(!window->grabWindow().isNull());
            if (!wantHtml) {
                click(find("bookmarksClearButton"));
                QTRY_VERIFY(importer.bookmarksFile().isEmpty());
            }
            if (wantJson) {
                click(history);
                QTRY_VERIFY(importer.choosing());
                QCOMPARE(picker.requested.value(), FilePicker::Kind::History);
                emit picker.selected(QUrl::fromLocalFile(json));
                QTRY_COMPARE(history->property("text").toString(), "BrowserHistory.json");
            }
            name->setProperty("text", QStringLiteral("    "));
            QVERIFY(!submit->isEnabled());
            const QString profileName = language == "pl" ? "Praca z domu" : "Demo $(echo 1)";
            name->setProperty("text", "  " + profileName + "  ");
            QTRY_VERIFY(submit->isEnabled());
            QVERIFY(!window->grabWindow().isNull());
            screenshot("choices");
            click(submit);
            QTRY_COMPARE(importer.error(), "Authorization declined");
            QVERIFY(importer.result().isEmpty());
            QVERIFY(find("importStatus")->isVisible());
            QFile args(dir.filePath("arguments"));
            QVERIFY(args.open(QIODevice::ReadOnly));
            QCOMPARE(args.readAll(), "import-files\n" + profileName.toUtf8() + "\n" + (wantHtml ? html.toUtf8() : QByteArray())
                     + "\n" + (wantJson ? json.toUtf8() : QByteArray()) + "\n");
            screenshot("declined");
            QVERIFY(writeFile(dir.filePath("approved"), ""));
            QVERIFY(!window->grabWindow().isNull());
            click(submit);
            QTRY_COMPARE(importer.result().value("id").toString(), "demo");
            auto *counts = find("importCounts");
            QVERIFY(counts && counts->isVisible());
            QCOMPARE(counts->property("text").toString().contains("23"), wantHtml);
            QCOMPARE(counts->property("text").toString().contains("97"), wantJson);
            QCOMPARE(find("importSkipped")->isVisible(), wantJson);
            if (wantJson) QVERIFY(find("importSkipped")->property("text").toString().contains("3"));
            screenshot("success");
            QVERIFY2(warnings.isEmpty(), qPrintable(warnings.join('\n')));
            return;
        }
        QTRY_COMPARE(importer.sources().size(), 3);
        QCOMPARE(importer.sources().first().toMap().value("label").toString(), "Chrome · Dom · Default");
        QCOMPARE(importer.sources().last().toMap().value("label").toString(), "Chrome · Dom · Profile 2");
        QTRY_VERIFY(find("browserSource") && find("importSubmit"));
        auto *dialog = window->findChild<QObject *>("browserImport");
        QTRY_VERIFY(dialog && dialog->property("opened").toBool());
        auto *source = find("browserSource");
        auto *field = find("importProfileName");
        auto *hint = find("wantEmailHint");
        auto *sessions = find("wantCookies");
        auto *status = find("importStatus");
        QVERIFY(hint && hint->isVisible());
        QVERIFY(field && find("wantBookmarks") && find("wantHistory") && find("wantExtensions"));
        QVERIFY2(warnings.isEmpty(), qPrintable(warnings.join('\n')));
        QTRY_COMPARE(source->property("currentIndex").toInt(), 0);
        QTRY_COMPARE(field->property("text").toString(), "Dom (Chrome)");
        QVERIFY(!find("wantHistory")->property("checked").toBool());
        QVERIFY(!find("wantExtensions")->property("checked").toBool());
        QVERIFY(!hint->property("checked").toBool());
        QTRY_VERIFY(hint->isEnabled());
        // Sessions are opt-in and alone take the administrator password.
        QVERIFY(sessions && sessions->isVisible() && sessions->isEnabled());
        QVERIFY(!sessions->property("checked").toBool());
        // The guidance lives in the footer, one line, and is visible before anything is chosen.
        QVERIFY(status->isVisible());
        QTRY_COMPARE(status->property("text").toString(), defaultGuide(language));
        QTRY_VERIFY(submit->isEnabled());
        QTRY_VERIFY(submit->mapRectToScene(submit->boundingRect()).bottom() <= window->height());
        screenshot("choices");
        click(hint);
        QTRY_VERIFY(hint->property("checked").toBool());
        click(source);
        QVERIFY(source->property("popup").value<QObject *>());
        QTRY_VERIFY(source->property("popup").value<QObject *>()->property("visible").toBool());
        QTest::keyClick(window, Qt::Key_Down);
        QTest::keyClick(window, Qt::Key_Return);
        QTRY_COMPARE(source->property("currentIndex").toInt(), 1);
        QTRY_COMPARE(field->property("text").toString(), "Office (Edge)");
        QTRY_VERIFY(!find("wantBookmarks")->isEnabled());
        QVERIFY(!hint->isVisible());
        QVERIFY(!hint->property("checked").toBool());
        QVERIFY(!sessions->isEnabled());
        QVERIFY(!submit->isEnabled());
        importer.start(1, "Unavailable", {{"emailHint", true}});
        QVERIFY(!importer.busy());
        importer.start(0, "Invalid", {{"emailHint", "true"}});
        QVERIFY(!importer.busy());
        source->setProperty("currentIndex", 0);
        QTRY_VERIFY(hint->isVisible());
        QVERIFY(!hint->property("checked").toBool());
        QTRY_VERIFY(sessions->isEnabled());
        QVERIFY(!sessions->property("checked").toBool());
        field->setProperty("text", QStringLiteral("Demo $(echo 1)"));
        find("wantBookmarks")->setProperty("checked", categories.contains("bookmarks"));
        find("wantHistory")->setProperty("checked", categories.contains("history"));
        find("wantExtensions")->setProperty("checked", categories.contains("extensions"));
        if (withHint) {
            click(hint);
        }
        if (withSessions) {
            QVERIFY(!window->grabWindow().isNull());
            click(sessions);
            QTRY_VERIFY(sessions->property("checked").toBool());
            QTRY_COMPARE(status->property("text").toString(), sessionsGuide(language));
        }
        // Guidance stays above the buttons at every size, even where the options scroll.
        if (!files) {
            QTRY_VERIFY(status->isVisible());
            QTRY_VERIFY(status->mapRectToScene(status->boundingRect()).bottom()
                        <= submit->mapRectToScene(submit->boundingRect()).top() + 1);
        }
        // Sign-in sessions sit above the secondary options, so the choice itself never scrolls away.
        QVERIFY(unclipped(sessions));
        // No option label is cut off at the right edge, whatever the language.
        for (const char *name : {"wantBookmarks", "wantHistory", "wantCookies", "wantExtensions", "wantEmailHint"}) {
            auto *option = find(name);
            auto *label = option->property("contentItem").value<QQuickItem *>();
            if (option->isVisible())
                QVERIFY2(label->implicitWidth() <= label->width() + 1, qPrintable(option->property("text").toString()));
        }
        if (size.height() >= 496) QVERIFY(unclipped(find("wantEmailHint")) || !find("wantEmailHint")->isVisible());
        QTRY_VERIFY(submit->isEnabled());
        click(submit);
        QTRY_COMPARE(importer.error(), "Authorization declined");
        QCOMPARE(field->property("text").toString(), "Demo $(echo 1)");
        QCOMPARE(hint->property("checked").toBool(), withHint);
        QCOMPARE(sessions->property("checked").toBool(), withSessions);
        QVERIFY(importer.result().isEmpty());
        QFile args(dir.filePath("arguments"));
        QVERIFY(args.open(QIODevice::ReadOnly));
        QCOMPARE(args.readAll(), "import-profile\nchrome:Default\nDemo $(echo 1)\n" + categories + "\n");
        screenshot("declined");
        QVERIFY(writeFile(dir.filePath("approved"), ""));
        click(submit);
        QTRY_COMPARE(importer.result().value("id").toString(), "demo");
        QCOMPARE(importer.result().value("emailHint").toInt(), withHint ? 1 : 0);
        QVERIFY(importer.error().isEmpty());
        QTRY_VERIFY(find("emailHintSaved"));
        QCOMPARE(find("emailHintSaved")->isVisible(), withHint);
        QTRY_VERIFY(find("sessionsShared"));
        QCOMPARE(find("sessionsShared")->isVisible(), withSessions);
        screenshot("success");
        QVERIFY2(warnings.isEmpty(), qPrintable(warnings.join('\n')));
    }

    void fileSelectionAndCancellation() {
        TestPicker picker;
        ImportView importer("/dev/null/omaspaces", nullptr, &picker);
        importer.setFileMode(true);
        importer.startFiles("Empty");
        QVERIFY(!importer.busy());
        importer.chooseFile("bookmarks");
        emit picker.failed();
        QCOMPARE(importer.error(), "File chooser unavailable");
        QVERIFY(!importer.choosing());
        for (const auto *invalid : {"https://example.test/data.html", "file://host/a", "file:relative", "file:///a%00b"}) {
            importer.chooseFile("bookmarks");
            emit picker.selected(QUrl(invalid));
            QCOMPARE(importer.error(), "Choose a local file");
            QVERIFY(importer.bookmarksFile().isEmpty());
        }
        importer.chooseFile("bookmarks");
        emit picker.selected(QUrl::fromLocalFile("/tmp/Test file.html"));
        QVERIFY(importer.error().isEmpty());
        importer.chooseFile("history");
        importer.startFiles("Ignored while choosing");
        QVERIFY(!importer.busy());
        importer.dismiss();
        QCOMPARE(picker.cancelCount, 1);
        QVERIFY(!importer.choosing());
        emit picker.selected(QUrl::fromLocalFile("/tmp/History.json"));
        QVERIFY(importer.historyFile().isEmpty());
        QVERIFY(importer.bookmarksFile().isEmpty());
    }

    void switchingToFilesStopsBlockedDiscovery() {
        QTemporaryDir dir;
        const auto command = dir.filePath("omaspaces");
        QVERIFY(writeFile(command, R"sh(#!/bin/sh
cd "$(dirname "$0")" || exit 1
case "$1" in
import-sources) : > scanning; exec sleep 15;;
import-files) echo "Invalid history file" >&2; exit 1;;
esac
)sh"));
        QVERIFY(QFile::setPermissions(command, QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner));
        TestPicker picker;
        ImportView importer(command, nullptr, &picker);
        importer.discover();
        QTRY_VERIFY(QFile::exists(dir.filePath("scanning")));
        QVERIFY(importer.busy());
        importer.setFileMode(true);
        QTRY_VERIFY(!importer.busy());
        QVERIFY(importer.error().isEmpty());
        importer.chooseFile("history");
        emit picker.selected(QUrl::fromLocalFile("/tmp/History.json"));
        importer.startFiles("Demo");
        QVERIFY(importer.importing());
        importer.setFileMode(false);
        QVERIFY(importer.fileMode());
        QTRY_COMPARE(importer.error(), "Invalid history file");
        QCOMPARE(importer.historyFile(), "History.json");
        importer.clearFile("history");
        QVERIFY(importer.error().isEmpty());
        QVERIFY(importer.historyFile().isEmpty());
    }

    void missingCli() {
        ImportView importer("/dev/null/omaspaces");
        importer.discover();
        QTRY_VERIFY(!importer.busy());
        QCOMPARE(importer.error(), "Import failed");
        QVERIFY(importer.sources().isEmpty());
    }
};

QTEST_MAIN(ImportTests)
#include "import_tests.moc"
