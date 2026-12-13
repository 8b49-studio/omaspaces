#pragma once

// Adapted from omacom/omacut, Copyright (c) 2026 David Heinemeier Hansson, MIT.
#include "filepicker.h"
#include <QVariantMap>

class QDBusMessage;
class QDBusPendingCallWatcher;

class PortalFilePicker final : public FilePicker {
    Q_OBJECT
public:
    explicit PortalFilePicker(QObject *parent = nullptr);
    ~PortalFilePicker() override;
    void open(Kind kind) override;
    void cancel() override;

private slots:
    void response(uint code, const QVariantMap &results, const QDBusMessage &message);

private:
    bool listen(const QString &path);
    void clear();
    QString m_path;
    QDBusPendingCallWatcher *m_watcher = nullptr;
};
