#pragma once

#include <QAbstractListModel>
#include <QByteArray>
#include <QList>
#include <QString>
#include <optional>

// Who a space is with right now, in the order the panel lists them: the ones
// that need the user come first.
enum class SpaceState { Waiting, Human, Agent, Kept };

struct Space {
    QString id;
    QString name;
    QString profile; // A profile's id; empty for a space that keeps nothing.
    SpaceState state = SpaceState::Agent;
    bool visible = false;
    QString revision;
};

struct Profile {
    QString id;
    QString name;

    bool operator==(const Profile &other) const { return id == other.id && name == other.name; }
};

struct Listing {
    QList<Space> spaces;
    QList<Profile> profiles;
    QString defaultProfile;
};

// What `omaspaces list` printed, or nothing when it isn't the list this panel
// knows: a field missing or of another type, a state it has no name for, or
// an id used twice. Fields it doesn't know are ignored, and never shown.
std::optional<Listing> parseListing(const QByteArray &json);

// The spaces as the window lists them. A new listing changes the rows that
// differ and leaves the rest alone, so the view keeps its selection and its
// scroll position through every refresh.
class SpaceModel : public QAbstractListModel {
    Q_OBJECT
    Q_PROPERTY(int waiting READ waiting NOTIFY waitingChanged)

public:
    enum Role {
        IdRole = Qt::UserRole + 1,
        RevisionRole,
        NameRole,
        ProfileNameRole,
        StatusRole,
        OnScreenRole,
        CanTakeRole,
        CanReturnRole,
        SectionStartRole,
    };

    using QAbstractListModel::QAbstractListModel;

    int rowCount(const QModelIndex &parent = {}) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

    int waiting() const { return m_waiting; }
    void apply(const Listing &listing);

signals:
    void waitingChanged();

private:
    struct Row {
        QString id;
        QString name;
        QString profileName;
        SpaceState state = SpaceState::Agent;
        bool onScreen = false;
        bool sectionStart = false;
        QString revision;

        bool operator==(const Row &other) const {
            return id == other.id && revision == other.revision && name == other.name && profileName == other.profileName && state == other.state
                && onScreen == other.onScreen && sectionStart == other.sectionStart;
        }
    };

    QList<Row> m_rows;
    int m_waiting = 0;
};
