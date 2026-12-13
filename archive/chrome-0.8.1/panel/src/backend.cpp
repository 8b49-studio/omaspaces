#include "backend.h"

#include <QFile>
#include <QFileInfo>
#include <QRegularExpression>
#include <QJsonDocument>
#include <QJsonObject>
#include <QMetaEnum>
#include <algorithm>
#include <QVariantMap>
#include <fcntl.h>
#include <sys/stat.h>
#include <unistd.h>

namespace {

const int listTimeout = 5000;
// Opening a space starts a browser, which can take a while on a cold start.
const int actionTimeout = 30000;

// The first line of what a command wrote to stderr, short enough for a banner.
QString firstLine(const QByteArray &text) {
    for (const QString &line : QString::fromUtf8(text).split('\n')) {
        if (!line.trimmed().isEmpty())
            return line.trimmed().left(200);
    }
    return {};
}

} // namespace

Backend::Backend(const QString &command, const QString &marker, QObject *parent)
    : QObject(parent), m_command(command), m_marker(marker) {
    // One write can produce several notifications. Keep a change arriving
    // during a read so its older reply cannot become the last displayed state.
    m_debounce.setSingleShot(true);
    m_debounce.setInterval(35);
    connect(&m_watcher, &QFileSystemWatcher::fileChanged, this, [this] {
        if (!m_watching)
            return;
        if (m_listing)
            m_changedDuringRead = true;
        else if (!m_busy)
            m_debounce.start();
    });
    connect(&m_debounce, &QTimer::timeout, this, &Backend::refresh);
}

Backend::~Backend() {
    // Nothing reports back while the members go.
    for (QProcess *process : findChildren<QProcess *>()) {
        process->disconnect(this);
        if (process->state() != QProcess::NotRunning) {
            process->kill();
            process->waitForFinished(1000);
        }
    }
}

QVariantList Backend::profiles() const {
    QVariantList profiles;
    for (const Profile &profile : m_profiles)
        profiles << QVariantMap{{"id", profile.id}, {"name", profile.name}};
    return profiles;
}

QString Backend::hintPath(const QString &id) const {
    static const QRegularExpression profileId(R"(^[a-z0-9][a-z0-9_-]{0,31}\z)");
    if (m_marker.isEmpty() || !profileId.match(id).hasMatch()
        || std::none_of(m_profiles.cbegin(), m_profiles.cend(), [&](const Profile &p) { return p.id == id; }))
        return {};
    const auto root = QFileInfo(m_marker).absolutePath();
    const auto profiles = root + "/profiles";
    const auto folder = profiles + "/" + id;
    if (QFileInfo(root).isSymLink() || QFileInfo(profiles).isSymLink() || QFileInfo(folder).isSymLink())
        return {};
    return folder + "/email-hint.txt";
}

bool Backend::hasLoginHint(const QString &id) const {
    const auto path = hintPath(id);
    if (path.isEmpty()) return false;
    const QFileInfo info(path);
    return !info.isSymLink() && info.isFile() && info.size() > 0 && info.size() <= 254;
}

QString Backend::loginHint(const QString &id) const {
    const auto path = hintPath(id);
    if (path.isEmpty()) return {};
    const int fd = ::open(QFile::encodeName(path).constData(), O_RDONLY | O_NOFOLLOW | O_CLOEXEC | O_NONBLOCK);
    if (fd < 0) return {};
    struct stat s{};
    char data[255];
    const bool valid = ::fstat(fd, &s) == 0 && S_ISREG(s.st_mode) && s.st_uid == ::getuid()
        && !(s.st_mode & 0077) && s.st_nlink == 1 && s.st_size > 0 && s.st_size <= 254;
    const auto length = valid ? ::read(fd, data, sizeof data) : -1;
    ::close(fd);
    if (length <= 0 || length != s.st_size) return {};
    const auto hint = QString::fromLatin1(data, length);
    static const QRegularExpression address(R"(^[a-zA-Z0-9._+%-]{1,64}@[a-zA-Z0-9-]+(?:\.[a-zA-Z0-9-]+)+\z)");
    return address.match(hint).hasMatch() ? hint : QString();
}

QString Backend::problem() const {
    return QMetaEnum::fromType<Problem>().valueToKey(m_problem);
}

void Backend::setWatching(bool watching) {
    if (watching == m_watching)
        return;
    m_watching = watching;
    if (watching) {
        if (!m_busy && !m_listing)
            refresh();
    } else {
        m_debounce.stop();
        if (!m_watcher.files().isEmpty())
            m_watcher.removePaths(m_watcher.files());
    }
    emit watchingChanged();
}

// Runs the command with these arguments and reports once: `started` is false
// when the command itself couldn't be run.
QProcess *Backend::launch(const QStringList &arguments, int timeout, std::function<void(const Outcome &)> done) {
    auto *process = new QProcess(this);
    process->setProgram(m_command);
    process->setArguments(arguments);
    process->setStandardInputFile(QProcess::nullDevice());
    connect(process, &QProcess::errorOccurred, this, [process, done](QProcess::ProcessError error) {
        // Every other error is followed by finished().
        if (error != QProcess::FailedToStart)
            return;
        process->deleteLater();
        done({});
    });
    connect(process, &QProcess::finished, this, [process, done](int code, QProcess::ExitStatus status) {
        process->deleteLater();
        done({true, code == 0 && status == QProcess::NormalExit, process->readAllStandardOutput(),
              firstLine(process->readAllStandardError())});
    });
    // A command that hangs is killed, and so reported as one that failed.
    QTimer::singleShot(timeout, process, &QProcess::kill);
    process->start();
    return process;
}

// A list asked for earlier may describe the spaces from before an action, so
// its answer is no longer wanted.
void Backend::dropListing() {
    if (!m_listing)
        return;
    m_listing->disconnect(this);
    connect(m_listing, &QProcess::finished, m_listing, &QObject::deleteLater);
    m_listing->kill();
    m_listing = nullptr;
}

void Backend::refresh() {
    m_debounce.stop();
    m_changedDuringRead = false;
    if (m_watching && m_watcher.files().isEmpty() && QFileInfo::exists(m_marker))
        m_watcher.addPath(m_marker);
    dropListing();
    m_listing = launch({"list"}, listTimeout, [this](const Outcome &outcome) {
        m_listing = nullptr;
        listed(outcome);
        if (!m_watching || m_busy)
            return;
        // A first run creates the marker as part of list. Read once after
        // subscribing in case another client changed a Space during startup.
        if (m_watcher.files().isEmpty() && QFileInfo::exists(m_marker)) {
            if (m_watcher.addPath(m_marker))
                m_changedDuringRead = true;
            else
                setProblem(ListFailed);
        }
        if (m_changedDuringRead)
            m_debounce.start();
    });
}

void Backend::listed(const Outcome &outcome) {
    const std::optional<Listing> listing = outcome.succeeded ? parseListing(outcome.output) : std::nullopt;
    if (!outcome.started) {
        setProblem(CommandMissing);
    } else if (!outcome.succeeded) {
        setProblem(ListFailed, outcome.complaint);
    } else if (!listing) {
        setProblem(ListUnreadable);
    } else {
        m_spaces.apply(*listing);
        if (listing->profiles != m_profiles || listing->defaultProfile != m_defaultProfile) {
            m_profiles = listing->profiles;
            m_defaultProfile = listing->defaultProfile;
            emit profilesChanged();
        }
        if (!m_loaded) {
            m_loaded = true;
            emit loadedChanged();
        }
        // What an action complained about stays until it is dismissed.
        if (m_problem == CommandMissing || m_problem == ListFailed || m_problem == ListUnreadable)
            setProblem(NoProblem);
    }

    if (!m_busy)
        return;
    if (const auto pending = std::exchange(m_pendingProfile, std::nullopt); pending && listing) {
        if (std::any_of(m_profiles.cbegin(), m_profiles.cend(), [&](const Profile &p) { return p.id == *pending; })) {
            if (m_openAfterCreate) {
                act({"new", "", *pending});
                return;
            }
            emit profileCreated(*pending);
        } else {
            setProblem(ProfileNotListed);
        }
    }
    settle();
}

void Backend::begin(const QStringList &arguments) {
    if (m_busy)
        return;
    m_busy = true;
    m_running.emplace();
    emit busyChanged();
    setProblem(NoProblem);
    act(arguments);
}

void Backend::createProfile(const QString &profileName, bool openSpace) {
    if (m_busy)
        return;
    m_pendingProfile.emplace();
    m_openAfterCreate = openSpace;
    begin({"profile", profileName});
}

// One step of an action. The panel stays busy until the list that follows it
// has arrived, so nothing acts on a state the action has just changed.
void Backend::act(const QStringList &arguments) {
    m_debounce.stop();
    dropListing();
    const auto action = arguments.constFirst();
    launch(arguments, actionTimeout, [this, action](const Outcome &outcome) {
        if (!outcome.succeeded)
            m_pendingProfile.reset();
        else if (m_pendingProfile)
            m_pendingProfile = QJsonDocument::fromJson(outcome.output).object().value("id").toString();
        if (!outcome.started) {
            setProblem(CommandMissing);
            settle();
            return;
        }
        if (!outcome.succeeded)
            setProblem(ActionFailed, outcome.complaint);
        else if (action == "take" || action == "show" || action == "openWindow" || action == "new"
                 || action == "chrome-settings")
            emit browserActivated();
        refresh();
    });
}

void Backend::settle() {
    m_busy = false;
    emit busyChanged();
    m_running.reset();
}

void Backend::dismissProblem() {
    setProblem(NoProblem);
}

void Backend::setProblem(Problem problem, const QString &detail) {
    if (problem == m_problem && detail == m_problemDetail)
        return;
    m_problem = problem;
    m_problemDetail = detail;
    emit problemChanged();
}
