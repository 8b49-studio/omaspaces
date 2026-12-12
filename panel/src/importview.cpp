#include "importview.h"

#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QHash>
#include <utility>

ImportView::ImportView(QString command, QObject *parent)
    : QObject(parent), m_command(std::move(command)) {
    connect(&m_process, &QProcess::errorOccurred, this, [this](QProcess::ProcessError error) {
        if (error == QProcess::FailedToStart)
            finished(false);
    });
    connect(&m_process, &QProcess::finished, this, [this](int code, QProcess::ExitStatus exit) {
        finished(exit == QProcess::NormalExit && code == 0);
    });
}

void ImportView::discover() {
    if (busy()) return;
    m_sources.clear();
    emit sourcesChanged();
    m_result.clear();
    m_import = false;
    run({"import-sources"});
}

void ImportView::start(int index, const QString &name, bool bookmarks, bool history, bool extensions) {
    if (busy() || index < 0 || index >= m_sources.size() || name.trimmed().isEmpty()) return;
    const auto source = m_sources[index].toMap();
    QStringList data;
    if (bookmarks && source.value("bookmarks").toBool()) data << "bookmarks";
    if (history && source.value("history").toBool()) data << "history";
    if (extensions && source.value("extensions").toBool()) data << "extensions";
    if (data.isEmpty()) return;
    m_import = true;
    run({"import-profile", source.value("id").toString(), name.trimmed(), data.join(',')});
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
            "Nothing to import", "Authorization unavailable"};
        // Only show known, translated errors. Keep filesystem paths and browser data out of the panel.
        m_error = messages.contains(detail) ? detail : "Import failed";
    }
    m_running.reset();
    if (!m_import) emit sourcesChanged();
    emit changed();
}
