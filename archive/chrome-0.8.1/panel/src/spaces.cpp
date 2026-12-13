#include "spaces.h"

#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSet>
#include <algorithm>

namespace {

std::optional<SpaceState> stateNamed(const QString &name) {
    if (name == "waiting") return SpaceState::Waiting;
    if (name == "human") return SpaceState::Human;
    if (name == "agent") return SpaceState::Agent;
    if (name == "kept") return SpaceState::Kept;
    return std::nullopt;
}

QString nameOf(SpaceState state) {
    switch (state) {
    case SpaceState::Waiting: return "waiting";
    case SpaceState::Human: return "human";
    case SpaceState::Agent: return "agent";
    case SpaceState::Kept: return "kept";
    }
    return {};
}

} // namespace

std::optional<Listing> parseListing(const QByteArray &json) {
    const QJsonDocument document = QJsonDocument::fromJson(json);
    const QJsonValue spaces = document.object().value("spaces"), profiles = document.object().value("profiles");
    if (!spaces.isArray() || !profiles.isArray())
        return std::nullopt;

    Listing listing;
    QSet<QString> ids;
    for (const QJsonValue &value : spaces.toArray()) {
        const QJsonObject object = value.toObject();
        const QJsonValue id = object.value("id"), name = object.value("name"), profile = object.value("profile"),
                         visible = object.value("visible");
        const auto revision = object.value("revision").toString();
        const auto state = stateNamed(object.value("state").toString());
        if (!id.isString() || id.toString().isEmpty() || ids.contains(id.toString()) || !name.isString()
            || !profile.isString() || !visible.isBool() || !state || revision.isEmpty())
            return std::nullopt;
        ids.insert(id.toString());
        listing.spaces.append({id.toString(), name.toString(), profile.toString(), *state, visible.toBool(),
                               revision});
    }

    ids.clear();
    for (const QJsonValue &value : profiles.toArray()) {
        const QJsonValue id = value.toObject().value("id"), name = value.toObject().value("name");
        if (!id.isString() || id.toString().isEmpty() || ids.contains(id.toString()) || !name.isString())
            return std::nullopt;
        ids.insert(id.toString());
        listing.profiles.append({id.toString(), name.toString()});
    }
    const auto preferred = document.object().value("defaultProfile");
    if (!preferred.isUndefined() && !preferred.isString())
        return std::nullopt;
    listing.defaultProfile = preferred.toString();
    if (!listing.defaultProfile.isEmpty() && !ids.contains(listing.defaultProfile))
        return std::nullopt;
    if (listing.defaultProfile.isEmpty() && !listing.profiles.isEmpty())
        listing.defaultProfile = listing.profiles.constFirst().id;
    return listing;
}

int SpaceModel::rowCount(const QModelIndex &parent) const {
    return parent.isValid() ? 0 : m_rows.size();
}

QVariant SpaceModel::data(const QModelIndex &index, int role) const {
    if (index.row() < 0 || index.row() >= m_rows.size())
        return {};
    const Row &row = m_rows[index.row()];
    switch (role) {
    case IdRole: return row.id;
    case RevisionRole: return row.revision;
    case NameRole: return row.name;
    case ProfileNameRole: return row.profileName;
    case StatusRole: return nameOf(row.state);
    case OnScreenRole: return row.onScreen;
    // `omaspaces take` is for a space the agent holds, `show` for the others;
    // `return` hands back one the user holds or was asked to look at.
    case CanTakeRole: return row.state == SpaceState::Agent || row.state == SpaceState::Waiting;
    case CanReturnRole: return row.state == SpaceState::Human || row.state == SpaceState::Waiting;
    case SectionStartRole: return row.sectionStart;
    }
    return {};
}

QHash<int, QByteArray> SpaceModel::roleNames() const {
    // "status" rather than "state", and "onScreen" rather than "visible":
    // a delegate is an Item, which has both of those already.
    return {
        {RevisionRole, "spaceRevision"},
        {IdRole, "spaceId"},          {NameRole, "name"},       {ProfileNameRole, "profileName"},
        {StatusRole, "status"},       {OnScreenRole, "onScreen"}, {CanTakeRole, "canTake"},
        {CanReturnRole, "canReturn"}, {SectionStartRole, "sectionStart"},
    };
}

void SpaceModel::apply(const Listing &listing) {
    QHash<QString, QString> profileNames;
    for (const Profile &profile : listing.profiles)
        profileNames.insert(profile.id, profile.name);

    QList<Row> rows;
    for (const Space &space : listing.spaces) {
        // A profile the list doesn't name shows as its id, rather than as none.
        rows.append({space.id, space.name, profileNames.value(space.profile, space.profile), space.state, space.visible,
                     false, space.revision});
    }
    std::stable_sort(rows.begin(), rows.end(), [](const Row &a, const Row &b) {
        if (a.state != b.state)
            return a.state < b.state;
        return a.state == SpaceState::Human && a.onScreen && !b.onScreen;
    });
    QSet<QString> ids;
    for (int i = 0; i < rows.size(); ++i) {
        rows[i].sectionStart = i == 0 || rows[i - 1].state != rows[i].state;
        ids.insert(rows[i].id);
    }

    for (int i = m_rows.size() - 1; i >= 0; --i) {
        if (ids.contains(m_rows[i].id))
            continue;
        beginRemoveRows({}, i, i);
        m_rows.removeAt(i);
        endRemoveRows();
    }
    for (int i = 0; i < rows.size(); ++i) {
        int from = i;
        while (from < m_rows.size() && m_rows[from].id != rows[i].id)
            ++from;
        if (from == m_rows.size()) {
            beginInsertRows({}, i, i);
            m_rows.insert(i, rows[i]);
            endInsertRows();
            continue;
        }
        if (from != i) {
            beginMoveRows({}, from, from, {}, i);
            m_rows.move(from, i);
            endMoveRows();
        }
        if (!(m_rows[i] == rows[i])) {
            m_rows[i] = rows[i];
            emit dataChanged(index(i), index(i));
        }
    }

    const int waiting = std::count_if(rows.begin(), rows.end(), [](const Row &row) { return row.state == SpaceState::Waiting; });
    if (waiting != m_waiting) {
        m_waiting = waiting;
        emit waitingChanged();
    }
}
