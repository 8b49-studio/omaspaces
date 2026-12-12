#pragma once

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

public:
    explicit ImportView(QString command, QObject *parent = nullptr);
    QVariantList sources() const { return m_sources; }
    QVariantMap result() const { return m_result; }
    QString error() const { return m_error; }
    bool busy() const { return m_running.has_value(); }
    bool importing() const { return busy() && m_import; }
    Q_INVOKABLE void discover();
    Q_INVOKABLE void start(int index, const QString &name, bool bookmarks, bool history, bool extensions);

signals:
    void changed();
    void sourcesChanged();

private:
    void run(const QStringList &arguments);
    void finished(bool success);
    QString m_command;
    QProcess m_process;
    QVariantList m_sources;
    QVariantMap m_result;
    QString m_error;
    bool m_import = false;
    std::optional<QEventLoopLocker> m_running;
};
