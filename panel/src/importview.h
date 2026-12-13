#pragma once

#include "filepicker.h"
#include <QEventLoopLocker>
#include <QObject>
#include <QProcess>
#include <QVariantList>
#include <QVariantMap>
#include <optional>

class ImportView final : public QObject {
    Q_OBJECT
    Q_PROPERTY(QVariantList sources READ sources NOTIFY sourcesChanged)
    Q_PROPERTY(QVariantMap result READ result NOTIFY changed)
    Q_PROPERTY(QString error READ error NOTIFY changed)
    Q_PROPERTY(bool busy READ busy NOTIFY changed)
    Q_PROPERTY(bool importing READ importing NOTIFY changed)
    Q_PROPERTY(bool fileMode READ fileMode NOTIFY changed)
    Q_PROPERTY(bool choosing READ choosing NOTIFY changed)
    Q_PROPERTY(QString bookmarksFile READ bookmarksFile NOTIFY changed)
    Q_PROPERTY(QString historyFile READ historyFile NOTIFY changed)

public:
    explicit ImportView(QString command, QObject *parent = nullptr, FilePicker *picker = nullptr);
    QVariantList sources() const { return m_sources; }
    QVariantMap result() const { return m_result; }
    QString error() const { return m_error; }
    bool busy() const { return m_running.has_value(); }
    bool importing() const { return busy() && m_import; }
    bool fileMode() const { return m_fileMode; }
    bool choosing() const { return m_pending.has_value(); }
    QString bookmarksFile() const;
    QString historyFile() const;
    Q_INVOKABLE void discover();
    Q_INVOKABLE void start(int index, const QString &name, const QVariantMap &selected);
    Q_INVOKABLE void setFileMode(bool files);
    Q_INVOKABLE void chooseFile(const QString &category);
    Q_INVOKABLE void clearFile(const QString &category);
    Q_INVOKABLE void dismiss();
    Q_INVOKABLE void startFiles(const QString &name);

signals:
    void changed();
    void sourcesChanged();

private:
    void run(const QStringList &arguments);
    void finished(bool success);
    QString m_command;
    FilePicker *m_picker;
    std::optional<FilePicker::Kind> m_pending;
    QString m_bookmarks, m_history;
    bool m_fileMode = false;
    QProcess m_process;
    QVariantList m_sources;
    QVariantMap m_result;
    QString m_error;
    bool m_import = false;
    std::optional<QEventLoopLocker> m_running;
};
