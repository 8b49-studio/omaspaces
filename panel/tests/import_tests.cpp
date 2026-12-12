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

    void importFromSettings() {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const auto command = dir.filePath("omaspaces");
        QVERIFY(writeFile(dir.filePath("language"), "pl"));
        QVERIFY(writeFile(command, R"sh(#!/bin/sh
cd "$(dirname "$0")" || exit 1
case "$1" in
list) echo '{"profiles":[{"id":"work","name":"Work"}],"spaces":[],"defaultProfile":"work"}';;
import-sources) echo '[{"browser":"Chrome","name":"Dom","id":"chrome:Default","bookmarks":true,"history":true,"extensions":true},{"browser":"Chromium","name":"Office","id":"chromium:Profile 1","bookmarks":false,"history":true,"extensions":false},{"browser":"Chrome","name":"Dom","id":"chrome:Profile 2","bookmarks":false,"history":false,"extensions":true}]';;
import-profile)
  printf '%s\n' "$@" > arguments
  if [ ! -f approved ]; then echo "Authorization declined" >&2; exit 1; fi
  echo '{"id":"demo","name":"Demo","bookmarks":8,"history":0,"extensions":2}';;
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
        window->resize(410, 420);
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
        QVERIFY(field && find("wantBookmarks") && find("wantHistory") && find("wantExtensions"));
        QVERIFY2(warnings.isEmpty(), qPrintable(warnings.join('\n')));
        QTRY_COMPARE(source->property("currentIndex").toInt(), 0);
        QTRY_COMPARE(field->property("text").toString(), "Dom (Chrome)");
        QVERIFY(!find("wantHistory")->property("checked").toBool());
        QVERIFY(!find("wantExtensions")->property("checked").toBool());
        QTRY_VERIFY(submit->isEnabled());
        QTRY_VERIFY(submit->mapRectToScene(submit->boundingRect()).bottom() <= window->height());
        if (const auto file = qEnvironmentVariable("OMASPACES_IMPORT_SHOT"); !file.isEmpty()) {
            QVERIFY(window->grabWindow().save(file));
        }
        click(source);
        QVERIFY(source->property("popup").value<QObject *>());
        QTRY_VERIFY(source->property("popup").value<QObject *>()->property("visible").toBool());
        QTest::keyClick(window, Qt::Key_Down);
        QTest::keyClick(window, Qt::Key_Return);
        QTRY_COMPARE(source->property("currentIndex").toInt(), 1);
        QTRY_COMPARE(field->property("text").toString(), "Office (Chromium)");
        QTRY_VERIFY(!find("wantBookmarks")->isEnabled());
        QVERIFY(!submit->isEnabled());
        source->setProperty("currentIndex", 0);
        field->setProperty("text", QStringLiteral("Demo $(echo 1)"));
        find("wantExtensions")->setProperty("checked", true);
        QTRY_VERIFY(submit->isEnabled());
        click(submit);
        QTRY_COMPARE(importer.error(), "Authorization declined");
        QCOMPARE(field->property("text").toString(), "Demo $(echo 1)");
        QVERIFY(find("wantExtensions")->property("checked").toBool());
        QVERIFY(importer.result().isEmpty());
        QFile args(dir.filePath("arguments"));
        QVERIFY(args.open(QIODevice::ReadOnly));
        QCOMPARE(args.readAll(), "import-profile\nchrome:Default\nDemo $(echo 1)\nbookmarks,extensions\n");
        QVERIFY(writeFile(dir.filePath("approved"), ""));
        click(submit);
        QTRY_COMPARE(importer.result().value("id").toString(), "demo");
        QVERIFY(importer.error().isEmpty());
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
