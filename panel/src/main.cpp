// omaspaces-panel — pick an OmaSpaces browser space, take it over or hand it back.

#include <QDir>
#include <QGuiApplication>
#include <QIcon>
#include <QKeySequence>
#include <QLocalServer>
#include <QLocalSocket>
#include <QLockFile>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQuickStyle>
#include <QQuickWindow>
#include <QStandardPaths>
#include <QTimer>
#include <QUrl>

#include "backend.h"
#include "importview.h"
#include "theme.h"
#include "translator.h"

int main(int argc, char *argv[]) {
    // The short-lived picker has only text and flat controls. Skip GPU setup.
    if (qEnvironmentVariableIsEmpty("QT_QUICK_BACKEND"))
        QQuickWindow::setSceneGraphBackend(QStringLiteral("software"));
    QGuiApplication app(argc, argv);
    app.setApplicationName("omaspaces-panel");
    app.setApplicationVersion("0.6.0");

    // Two launches can race before Hyprland sees the first window to focus.
    const auto session = QStandardPaths::writableLocation(QStandardPaths::RuntimeLocation) + "/omaspaces-panel";
    QLockFile lock(session + ".lock");
    lock.setStaleLockTime(0);
    QLocalServer newRequests, settingsRequests;
    if (qEnvironmentVariableIsEmpty("OMARCHY_LOOK_SCREENSHOT")) {
        const auto newEndpoint = session + ".new";
        const auto settingsEndpoint = session + ".settings";
        if (!lock.tryLock()) {
            if (lock.error() != QLockFile::LockFailedError) {
                qCritical("Cannot lock the OmaSpaces picker in the session runtime directory");
                return 1;
            }
            const bool settings = app.arguments().contains("--settings");
            if (settings || app.arguments().contains("--new")) {
                QLocalSocket request;
                request.connectToServer(settings ? settingsEndpoint : newEndpoint);
                if (!request.waitForConnected(500)) {
                    qCritical("Cannot contact the existing OmaSpaces picker");
                    return 1;
                }
            }
            return 0;
        }
        // Only the lock owner may clear a stale socket after a crash.
        const auto listen = [](QLocalServer &server, const QString &endpoint) {
            QLocalServer::removeServer(endpoint);
            server.setSocketOptions(QLocalServer::UserAccessOption);
            if (!server.listen(endpoint))
                qWarning("Cannot listen for OmaSpaces panel requests");
        };
        listen(newRequests, newEndpoint);
        listen(settingsRequests, settingsEndpoint);
    }

    // Matches the window to omaspaces-panel.desktop, so the compositor (Wayland app_id)
    // and the launcher pick up the installed icon. The compiled-in copy covers
    // a run from build/, and needs qt6-svg's icon engine.
    app.setDesktopFileName("omaspaces-panel");
    app.setWindowIcon(QIcon::fromTheme("omaspaces-panel", QIcon(":/omaspaces-panel.svg")));

    QQuickStyle::setStyle("Material");

    // Installed before anything is translated, and every qsTr() binding is
    // re-evaluated when the Omarchy language changes.
    Translator translator;
    app.installTranslator(&translator);

    Theme theme;
    // The omaspaces command is installed beside this one; OMASPACES_CLI names
    // another for a test or a run from build/.
    const QString state = qEnvironmentVariable("XDG_STATE_HOME", QDir::homePath() + "/.local/state");
    const QString root = qEnvironmentVariable("OMASPACES_HOME", state + "/omaspaces");
    const QString command = qEnvironmentVariable("OMASPACES_CLI", QDir(QCoreApplication::applicationDirPath()).filePath("omaspaces"));
    Backend backend(command, root + "/desktop.changed");
    ImportView importer(command);

    QQmlApplicationEngine engine;
    QObject::connect(&translator, &Translator::changed, &engine, &QQmlEngine::retranslate);
    engine.rootContext()->setContextProperty("translator", &translator);
    engine.rootContext()->setContextProperty("theme", &theme);
    engine.rootContext()->setContextProperty("backend", &backend);
    engine.rootContext()->setContextProperty("profileImport", &importer);
    engine.load(QUrl("qrc:/Main.qml"));
    if (engine.rootObjects().isEmpty())
        return 1;
    auto *panel = qobject_cast<QQuickWindow *>(engine.rootObjects().first());
    QObject::connect(&backend, &Backend::browserActivated, panel, &QWindow::close);
    const auto route = [panel](QLocalServer &server, const char *method) {
        QObject::connect(&server, &QLocalServer::newConnection, panel, [&server, panel, method] {
            while (auto *request = server.nextPendingConnection()) {
                request->deleteLater();
                QMetaObject::invokeMethod(panel, method);
            }
        });
    };
    route(newRequests, "requestNewSpace");
    route(settingsRequests, "requestSettings");

    // `omarchy agent look app` runs the app offscreen with these set, to see
    // the window without a display: size it to OMARCHY_LOOK_SIZE when given,
    // press the keys in OMARCHY_LOOK_KEYS through the window's Shortcuts,
    // save it once it has settled, and quit.
    if (const QString shot = qEnvironmentVariable("OMARCHY_LOOK_SCREENSHOT"); !shot.isEmpty()) {
        const QStringList size = qEnvironmentVariable("OMARCHY_LOOK_SIZE").split('x');
        if (auto *window = qobject_cast<QQuickWindow *>(engine.rootObjects().constFirst()); window && size.size() == 2)
            window->resize(size[0].toInt(), size[1].toInt());
        const QStringList keys = qEnvironmentVariable("OMARCHY_LOOK_KEYS").split(' ', Qt::SkipEmptyParts);
        for (int i = 0; i < keys.size(); ++i) {
            QTimer::singleShot(800 + i * 300, &app, [&engine, key = QKeySequence(keys[i])] {
                for (QObject *shortcut : engine.rootObjects().constFirst()->findChildren<QObject *>()) {
                    if (qstrcmp(shortcut->metaObject()->className(), "QQuickShortcut") == 0
                        && shortcut->property("enabled").toBool()
                        && QKeySequence(shortcut->property("sequence").toString()) == key) {
                        QMetaObject::invokeMethod(shortcut, "activated");
                        break;
                    }
                }
            });
        }
        const int delay = qEnvironmentVariableIsSet("OMARCHY_LOOK_DELAY_MS") ? qEnvironmentVariableIntValue("OMARCHY_LOOK_DELAY_MS") : 1500;
        QTimer::singleShot(800 + keys.size() * 300 + delay, &app, [&engine, shot] {
            if (auto *window = qobject_cast<QQuickWindow *>(engine.rootObjects().constFirst()))
                window->grabWindow().save(shot);
            QCoreApplication::quit();
        });
    }

    return app.exec();
}
