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
}

class ImportTests : public QObject {
    Q_OBJECT

private slots:
    void initTestCase() { QQuickStyle::setStyle("Material"); }

    void importFromSettings_data() {
        QTest::addColumn<QSize>("size");
        QTest::addColumn<QByteArray>("language");
        QTest::addColumn<QByteArray>("categories");
        QTest::newRow("pl-small") << QSize(410, 420) << QByteArray("pl") << QByteArray("emailHint");
        QTest::newRow("pl-normal") << QSize(460, 496) << QByteArray("pl") << QByteArray("bookmarks,extensions,emailHint");
        QTest::newRow("en-small") << QSize(410, 420) << QByteArray("en") << QByteArray("bookmarks,extensions");
        QTest::newRow("da-small") << QSize(410, 420) << QByteArray("da") << QByteArray("history,emailHint");
    }

    void importFromSettings() {
        QFETCH(QSize, size);
        QFETCH(QByteArray, language);
        QFETCH(QByteArray, categories);
        const bool withHint = categories.contains("emailHint");
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const auto command = dir.filePath("omaspaces");
        QVERIFY(writeFile(dir.filePath("language"), language));
        QVERIFY(writeFile(command, R"sh(#!/bin/sh
cd "$(dirname "$0")" || exit 1
case "$1" in
list) echo '{"profiles":[{"id":"work","name":"Work"}],"spaces":[],"defaultProfile":"work"}';;
import-sources) echo '[
  {"browser":"Chrome","name":"Dom","id":"chrome:Default","bookmarks":true,"history":true,"extensions":true,"emailHint":true},
  {"browser":"Edge","name":"Office","id":"edge:Profile 1","bookmarks":false,"history":true,"extensions":false,"emailHint":false},
  {"browser":"Chrome","name":"Dom","id":"chrome:Profile 2","bookmarks":false,"history":false,"extensions":true}
]';;
import-profile)
  printf '%s\n' "$@" > arguments
  if [ ! -f approved ]; then echo "Authorization declined" >&2; exit 1; fi
  categories=$4
  count() { case ",$categories," in *",$1,"*) echo 1;; *) echo 0;; esac; }
  printf '{"id":"demo","name":"Demo","bookmarks":%s,"history":%s,"extensions":%s,"emailHint":%s}\n' \
      "$(count bookmarks)" "$(count history)" "$(count extensions)" "$(count emailHint)";;
*) exit 7;;
esac
)sh"));
        QVERIFY(QFile::setPermissions(command, QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner));
        Backend backend(command, dir.filePath("marker"));
        ImportView importer(command);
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
        auto click = [window](QQuickItem *item) {
            QVERIFY(!window->grabWindow().isNull());
            QTest::mouseClick(window, Qt::LeftButton, {}, item->mapToScene(item->boundingRect().center()).toPoint());
        };
        QTRY_VERIFY(find("importButton") && find("importButton")->isVisible());
        click(find("importButton"));
        QTRY_COMPARE(importer.sources().size(), 3);
        QCOMPARE(importer.sources().first().toMap().value("label").toString(), "Chrome · Dom · Default");
        QCOMPARE(importer.sources().last().toMap().value("label").toString(), "Chrome · Dom · Profile 2");
        QTRY_VERIFY(find("browserSource") && find("importSubmit"));
        auto *dialog = window->findChild<QObject *>("browserImport");
        QTRY_VERIFY(dialog && dialog->property("opened").toBool());
        auto *source = find("browserSource");
        auto *field = find("importProfileName");
        auto *submit = find("importSubmit");
        auto *hint = find("wantEmailHint");
        QVERIFY(hint && hint->isVisible());
        QVERIFY(field && find("wantBookmarks") && find("wantHistory") && find("wantExtensions"));
        QVERIFY2(warnings.isEmpty(), qPrintable(warnings.join('\n')));
        QTRY_COMPARE(source->property("currentIndex").toInt(), 0);
        QTRY_COMPARE(field->property("text").toString(), "Dom (Chrome)");
        QVERIFY(!find("wantHistory")->property("checked").toBool());
        QVERIFY(!find("wantExtensions")->property("checked").toBool());
        QVERIFY(!hint->property("checked").toBool());
        QTRY_VERIFY(hint->isEnabled());
        QTRY_VERIFY(submit->isEnabled());
        QTRY_VERIFY(submit->mapRectToScene(submit->boundingRect()).bottom() <= window->height());
        auto screenshot = [window](const QString &stage) {
            const auto file = qEnvironmentVariable("OMASPACES_IMPORT_SHOT");
            if (file.isEmpty()) return;
            QTest::qWait(300);
            const auto output = QTest::currentDataTag() == QByteArray("pl-small") && stage == "choices"
                ? file : QStringLiteral("%1-%2-%3.png").arg(file, QTest::currentDataTag(), stage);
            QVERIFY(window->grabWindow().save(output));
        };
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
        QVERIFY(!submit->isEnabled());
        importer.start(1, "Unavailable", {{"emailHint", true}});
        QVERIFY(!importer.busy());
        importer.start(0, "Invalid", {{"emailHint", "true"}});
        QVERIFY(!importer.busy());
        source->setProperty("currentIndex", 0);
        QTRY_VERIFY(hint->isVisible());
        QVERIFY(!hint->property("checked").toBool());
        field->setProperty("text", QStringLiteral("Demo $(echo 1)"));
        find("wantBookmarks")->setProperty("checked", categories.contains("bookmarks"));
        find("wantHistory")->setProperty("checked", categories.contains("history"));
        find("wantExtensions")->setProperty("checked", categories.contains("extensions"));
        if (withHint) {
            click(hint);
        }
        QTRY_VERIFY(submit->isEnabled());
        click(submit);
        QTRY_COMPARE(importer.error(), "Authorization declined");
        QCOMPARE(field->property("text").toString(), "Demo $(echo 1)");
        QCOMPARE(hint->property("checked").toBool(), withHint);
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
        screenshot("success");
        QVERIFY2(warnings.isEmpty(), qPrintable(warnings.join('\n')));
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
