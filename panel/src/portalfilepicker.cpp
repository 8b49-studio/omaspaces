// Adapted from omacom/omacut, Copyright (c) 2026 David Heinemeier Hansson, MIT.
#include "portalfilepicker.h"

#include <QDBusConnection>
#include <QDBusMessage>
#include <QDBusMetaType>
#include <QDBusObjectPath>
#include <QDBusPendingCallWatcher>
#include <QDBusPendingReply>
#include <QDBusServiceWatcher>
#include <QUuid>

namespace {
constexpr auto portal = "org.freedesktop.portal.Desktop";
constexpr auto request = "org.freedesktop.portal.Request";
// FileChooser.filters has signature a(sa(us)). Type 0 is a filename glob.
using Rule = std::pair<uint, QString>;
using Rules = QList<Rule>;
using Filter = std::pair<QString, Rules>;
using Filters = QList<Filter>;
}

PortalFilePicker::PortalFilePicker(QObject *parent) : FilePicker(parent) {
    qDBusRegisterMetaType<Rule>();
    qDBusRegisterMetaType<Rules>();
    qDBusRegisterMetaType<Filter>();
    qDBusRegisterMetaType<Filters>();
    auto *service = new QDBusServiceWatcher(portal, QDBusConnection::sessionBus(),
                                            QDBusServiceWatcher::WatchForOwnerChange, this);
    connect(service, &QDBusServiceWatcher::serviceOwnerChanged, this,
            [this](const QString &, const QString &oldOwner, const QString &) {
        if (!m_path.isEmpty() && !oldOwner.isEmpty()) {
            clear();
            emit failed();
        }
    });
}

PortalFilePicker::~PortalFilePicker() {
    cancel();
}

void PortalFilePicker::open(Kind kind) {
    cancel();
    auto bus = QDBusConnection::sessionBus();
    const auto token = "omaspaces_" + QUuid::createUuid().toString(QUuid::Id128);
    const auto sender = bus.baseService().mid(1).replace('.', '_');
    // Listen before OpenFile so an immediate response is never lost.
    if (!bus.isConnected() || !listen("/org/freedesktop/portal/desktop/request/" + sender + "/" + token)) {
        clear();
        emit failed();
        return;
    }
    const bool history = kind == Kind::History;
    const auto title = history ? tr("Google Takeout history (JSON)") : tr("Chrome bookmarks (HTML)");
    const Rules rules = history ? Rules{{0, "*.json"}, {0, "*.JSON"}}
                                : Rules{{0, "*.html"}, {0, "*.htm"}, {0, "*.HTML"}, {0, "*.HTM"}};
    const Filters filters{{title, rules}, {tr("All files"), {{0, "*"}}}};
    QVariantMap options{{"handle_token", token}, {"modal", true}, {"multiple", false},
                        {"filters", QVariant::fromValue(filters)}};
    auto message = QDBusMessage::createMethodCall(portal, "/org/freedesktop/portal/desktop",
                                                  "org.freedesktop.portal.FileChooser", "OpenFile");
    message << QString() << title << options;
    auto *watcher = new QDBusPendingCallWatcher(bus.asyncCall(message), this);
    m_watcher = watcher;
    connect(watcher, &QDBusPendingCallWatcher::finished, this, [this, watcher] {
        if (m_watcher != watcher) return;
        QDBusPendingReply<QDBusObjectPath> reply = *watcher;
        watcher->deleteLater();
        m_watcher = nullptr;
        if (reply.isError()) {
            clear();
            emit failed();
        } else if (reply.value().path() != m_path) {
            // Older portal versions can return a different request handle.
            clear();
            if (!listen(reply.value().path())) {
                clear();
                emit failed();
            }
        }
    });
}

bool PortalFilePicker::listen(const QString &path) {
    m_path = path;
    return QDBusConnection::sessionBus().connect(portal, path, request, "Response", this,
                                              SLOT(response(uint,QVariantMap,QDBusMessage)));
}

void PortalFilePicker::response(uint code, const QVariantMap &results, const QDBusMessage &message) {
    if (m_path.isEmpty() || message.path() != m_path) return;
    clear();
    const auto uris = results.value("uris").toStringList();
    // GTK sends 1 for Cancel, but 2 with an explicit empty URI list for Esc.
    if (code == 1 || (code == 2 && results.contains("uris") && uris.isEmpty())) emit canceled();
    else if (code == 0 && uris.size() == 1) emit selected(QUrl(uris.first(), QUrl::StrictMode));
    else emit failed();
}

void PortalFilePicker::cancel() {
    if (m_path.isEmpty()) return;
    QDBusConnection::sessionBus().send(QDBusMessage::createMethodCall(portal, m_path, request, "Close"));
    clear();
}

void PortalFilePicker::clear() {
    if (m_watcher) {
        m_watcher->deleteLater();
        m_watcher = nullptr;
    }
    if (!m_path.isEmpty()) {
        QDBusConnection::sessionBus().disconnect(portal, m_path, request, "Response", this,
                                               SLOT(response(uint,QVariantMap,QDBusMessage)));
        m_path.clear();
    }
}
