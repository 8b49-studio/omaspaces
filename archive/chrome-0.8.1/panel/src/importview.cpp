#include "importview.h"
#include "portalfilepicker.h"

#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QHash>
#include <utility>

ImportView::ImportView(QString command, QObject *parent, FilePicker *picker)
    : QObject(parent), m_command(std::move(command)), m_picker(picker ? picker : new PortalFilePicker(this)) {
    connect(m_picker, &FilePicker::selected, this, [this](const QUrl &url) {
        if (!choosing()) return;
        const auto path = url.toLocalFile();
        if (!url.isValid() || !url.isLocalFile() || !url.authority().isEmpty() || url.hasQuery()
            || url.hasFragment() || !path.startsWith('/') || path.contains(QChar::Null)
            || QFileInfo(path).fileName().isEmpty()) {
            m_error = "Choose a local file";
        } else if (*m_pending == FilePicker::Kind::History) {
            m_history = path;
        } else {
            m_bookmarks = path;
        }
        m_pending.reset();
        emit changed();
    });
    connect(m_picker, &FilePicker::canceled, this, [this] {
        m_pending.reset();
        emit changed();
    });
    connect(m_picker, &FilePicker::failed, this, [this] {
        m_pending.reset();
        m_error = "File chooser unavailable";
        emit changed();
    });
    connect(&m_process, &QProcess::errorOccurred, this, [this](QProcess::ProcessError error) {
        if (error == QProcess::FailedToStart)
            finished(false);
    });
    connect(&m_process, &QProcess::finished, this, [this](int code, QProcess::ExitStatus exit) {
        finished(exit == QProcess::NormalExit && code == 0);
    });
}

void ImportView::discover() {
    if (busy() || choosing()) return;
    m_fileMode = false;
    m_sources.clear();
    emit sourcesChanged();
    m_result.clear();
    m_import = false;
    run({"import-sources"});
}

void ImportView::start(int index, const QString &name, const QVariantMap &selected) {
    if (fileMode() || busy() || index < 0 || index >= m_sources.size() || name.trimmed().isEmpty()) return;
    const auto source = m_sources[index].toJsonObject();
    const auto requested = QJsonObject::fromVariantMap(selected);
    QStringList data;
    for (const auto *key : {"bookmarks", "history", "extensions", "emailHint", "cookies"})
        if (requested.value(key).toBool() && source.value(key).toBool()) data << key;
    if (data.isEmpty()) return;
    m_import = true;
    run({"import-profile", source.value("id").toString(), name.trimmed(), data.join(',')});
}

QString ImportView::bookmarksFile() const { return QFileInfo(m_bookmarks).fileName(); }
QString ImportView::historyFile() const { return QFileInfo(m_history).fileName(); }

void ImportView::setFileMode(bool files) {
    if (files == fileMode() || choosing() || importing() || !m_result.isEmpty()) return;
    if (!files && m_sources.isEmpty()) {
        discover();
        return;
    }
    m_error.clear();
    m_fileMode = files;
    // A stalled profile scan must never prevent a manual file import.
    if (busy()) m_process.kill();
    emit changed();
}

void ImportView::chooseFile(const QString &category) {
    if (!fileMode() || busy() || choosing() || !m_result.isEmpty()) return;
    if (category == "history") m_pending = FilePicker::Kind::History;
    else if (category == "bookmarks") m_pending = FilePicker::Kind::Bookmarks;
    else return;
    m_error.clear();
    emit changed();
    m_picker->open(*m_pending);
}

void ImportView::clearFile(const QString &category) {
    if (!fileMode() || busy() || choosing()) return;
    if (category == "history") m_history.clear();
    else if (category == "bookmarks") m_bookmarks.clear();
    else return;
    m_error.clear();
    emit changed();
}

void ImportView::dismiss() {
    if (choosing()) m_picker->cancel();
    m_pending.reset();
    m_bookmarks.clear();
    m_history.clear();
    emit changed();
}

void ImportView::startFiles(const QString &name) {
    if (!fileMode() || busy() || choosing() || !m_result.isEmpty() || name.trimmed().isEmpty()
        || (m_bookmarks.isEmpty() && m_history.isEmpty())) return;
    m_import = true;
    run({"import-files", name.trimmed(), m_bookmarks, m_history});
}

void ImportView::run(const QStringList &arguments) {
    m_error.clear();
    m_running.emplace();
    emit changed();
    m_process.setStandardInputFile(QProcess::nullDevice());
    m_process.start(m_command, arguments);
}

void ImportView::finished(bool success) {
    if (!busy()) return;
    const auto reply = QJsonDocument::fromJson(m_process.readAllStandardOutput());
    const auto detail = QString::fromUtf8(m_process.readAllStandardError()).trimmed();
    if (!m_import && fileMode()) {
        // Discard the result of a scan canceled by switching to files.
        m_running.reset();
        emit changed();
        return;
    }
    if (success && m_import && !reply.object().value("id").toString().isEmpty()) {
        m_result = reply.object().toVariantMap();
    } else if (success && !m_import && reply.isArray()) {
        QHash<QString, int> counts;
        for (auto item : reply.array()) {
            auto row = item.toObject();
            if (row.value("id").toString().isEmpty() || row.value("name").toString().isEmpty()) continue;
            row["label"] = row.value("browser").toString() + " · " + row.value("name").toString();
            ++counts[row["label"].toString().toCaseFolded()];
            m_sources.append(row.toVariantMap());
        }
        for (auto &entry : m_sources) {
            auto row = entry.toMap();
            const auto label = row.value("label").toString();
            if (counts.value(label.toCaseFolded()) > 1) {
                row["label"] = label + " · " + row.value("id").toString().section(':', 1);
                entry = row;
            }
        }
    } else {
        static const QStringList messages = {"Profile already exists", "Invalid profile name", "Unknown source profile",
            "Choose available data", "History unavailable. Close the source browser and retry.", "Authorization declined",
            "Nothing to import", "Authorization unavailable", "Invalid bookmarks file", "Invalid history file",
            "Import file changed", "File too large", "Choose at least one file",
            "Sign-in data unavailable. Close the source browser and retry.",
            "Keyring access declined. Unlock the keyring and retry.",
            "Keyring unavailable. Unlock the login keyring and retry."};
        // Only show known, translated errors. Keep filesystem paths and browser data out of the panel.
        m_error = messages.contains(detail) ? detail : "Import failed";
    }
    m_running.reset();
    if (!m_import) emit sourcesChanged();
    emit changed();
}
