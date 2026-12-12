#pragma once

#include <QEventLoopLocker>
#include <QFileSystemWatcher>
#include <QObject>
#include <QPointer>
#include <QProcess>
#include <QTimer>
#include <QVariantList>
#include <functional>
#include <optional>

#include "spaces.h"

// The CLI owns Space operations. An optional login hint stays local to the
// picker, out of the CLI, browser, agent API, and desktop notifications.
class Backend : public QObject {
    Q_OBJECT
    Q_PROPERTY(SpaceModel *spaces READ spaces CONSTANT)
    Q_PROPERTY(QVariantList profiles READ profiles NOTIFY profilesChanged)
    Q_PROPERTY(QString defaultProfile READ defaultProfile NOTIFY profilesChanged)
    Q_PROPERTY(bool loaded READ loaded NOTIFY loadedChanged)
    Q_PROPERTY(bool busy READ busy NOTIFY busyChanged)
    Q_PROPERTY(QString problem READ problem NOTIFY problemChanged)
    Q_PROPERTY(QString problemDetail READ problemDetail NOTIFY problemChanged)
    Q_PROPERTY(bool watching READ watching WRITE setWatching NOTIFY watchingChanged)

public:
    // The window words these itself, so they follow a change of language.
    enum Problem { NoProblem, CommandMissing, ListFailed, ListUnreadable, ActionFailed, ProfileNotListed };
    Q_ENUM(Problem)

    explicit Backend(const QString &command, const QString &marker = {}, QObject *parent = nullptr);
    ~Backend() override;

    SpaceModel *spaces() { return &m_spaces; }
    QVariantList profiles() const;
    QString defaultProfile() const { return m_defaultProfile; }
    bool loaded() const { return m_loaded; }
    bool busy() const { return m_busy; }
    QString problem() const;
    QString problemDetail() const { return m_problemDetail; }
    bool watching() const { return m_watching; }
    void setWatching(bool watching);

    Q_INVOKABLE void refresh();
    Q_INVOKABLE bool hasLoginHint(const QString &id) const;
    Q_INVOKABLE QString loginHint(const QString &id) const;
    Q_INVOKABLE void take(const QString &id, const QString &revision) { begin({"take", id, revision}); }
    Q_INVOKABLE void show(const QString &id, const QString &revision) { begin({"show", id, revision}); }
    Q_INVOKABLE void openWindow(const QString &id, const QString &revision) { begin({"openWindow", id, revision}); }
    Q_INVOKABLE void giveBack(const QString &id, const QString &revision) { begin({"return", id, revision}); }
    Q_INVOKABLE void close(const QString &id, const QString &revision) { begin({"close", id, revision}); }
    Q_INVOKABLE void open(const QString &profileId) {
        if (!profileId.isEmpty()) begin({"new", "", profileId});
    }
    Q_INVOKABLE void createProfile(const QString &name, bool openSpace);
    Q_INVOKABLE void renameProfile(const QString &id, const QString &name) { begin({"profile-rename", id, name}); }
    Q_INVOKABLE void setDefaultProfile(const QString &id) { begin({"profile-default", id}); }
    Q_INVOKABLE void chromeSettings(const QString &id) { begin({"chrome-settings", id}); }
    Q_INVOKABLE void rename(const QString &id, const QString &name) { begin({"rename", id, name}); }
    Q_INVOKABLE void dismissProblem();

signals:
    void profilesChanged();
    void profileCreated(const QString &id);
    void loadedChanged();
    void busyChanged();
    void problemChanged();
    void watchingChanged();
    void browserActivated();

private:
    struct Outcome {
        bool started = false;
        bool succeeded = false;
        QByteArray output;
        QString complaint;
    };
    QProcess *launch(const QStringList &arguments, int timeout, std::function<void(const Outcome &)> done);
    void dropListing();
    void begin(const QStringList &arguments);
    void act(const QStringList &arguments);
    void listed(const Outcome &outcome);
    void settle();
    void setProblem(Problem problem, const QString &detail = {});
    QString hintPath(const QString &id) const;

    QString m_command;
    SpaceModel m_spaces;
    QList<Profile> m_profiles;
    QString m_defaultProfile;
    bool m_loaded = false;
    bool m_busy = false;
    Problem m_problem = NoProblem;
    QString m_problemDetail;
    QString m_marker;
    QFileSystemWatcher m_watcher;
    QTimer m_debounce;
    bool m_watching = false;
    bool m_changedDuringRead = false;
    QPointer<QProcess> m_listing;
    std::optional<QString> m_pendingProfile;
    bool m_openAfterCreate = false;
    // Closing the window mid-action lets the command finish before the app goes.
    std::optional<QEventLoopLocker> m_running;
};
