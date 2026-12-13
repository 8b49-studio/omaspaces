#pragma once

// Adapted from omacom/omacut, Copyright (c) 2026 David Heinemeier Hansson, MIT.
#include <QObject>
#include <QUrl>

class FilePicker : public QObject {
    Q_OBJECT
public:
    using QObject::QObject;
    enum class Kind { Bookmarks, History };
    virtual void open(Kind kind) = 0;
    virtual void cancel() = 0;

signals:
    void selected(const QUrl &url);
    void canceled();
    void failed();
};
