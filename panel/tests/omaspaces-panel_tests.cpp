#include <QClipboard>
#include <QDir>
#include <QIcon>
#include <QFile>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLocalServer>
#include <QLocalSocket>
#include <QLockFile>
#include <QProcess>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQuickItem>
#include <QQuickStyle>
#include <QQuickWindow>
#include <QRegularExpression>
#include <QSaveFile>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QtTest>

#include "backend.h"
#include "importview.h"
#include "spaces.h"
#include "theme.h"
#include "translator.h"

namespace {

bool write(const QString &path, const QByteArray &contents) {
    QFile file(path);
    return file.open(QIODevice::WriteOnly) && file.write(contents) == contents.size();
}

int lines(const QString &path) {
    QFile file(path);
    return file.open(QIODevice::ReadOnly) ? file.readAll().count('\n') : 0;
}

// The window's item with this objectName. What a Repeater, ListView or Loader
// makes isn't a QObject child of the window, so findChild never finds it; walk
// the items instead. Popups aren't items: find those with findChild.
QQuickItem *item(QQuickItem *from, const QString &name) {
    for (auto *child : from->childItems()) {
        if (child->objectName() == name)
            return child;
        if (auto *found = item(child, name))
            return found;
    }
    return nullptr;
}

// A hyprctl that answers with response.json beside it and counts its calls.
QString fakeHyprctl(const QString &directory) {
    const QString command = directory + "/hyprctl";
    write(command, "#!/bin/bash\necho >> '" + directory.toUtf8() + "/calls'\ncat '" + directory.toUtf8()
                       + "/response.json'\n");
    QFile::setPermissions(command, QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner);
    return command;
}

// A stand-in for the omaspaces command. `list` prints list.json. Anything
// else is noted in calls, one line a call with its arguments joined by a bar,
// then fails with what the file fail holds, or makes next.json the list.
QString fakeOmaspaces(const QString &directory) {
    const QString command = directory + "/omaspaces";
    write(command, "#!/bin/bash\ndir='" + directory.toUtf8() + "'\n"
                   "if [[ $1 == list ]]; then echo >> \"$dir/lists\"; cat \"$dir/list.json\"; exit; fi\n"
                   "( IFS='|'; echo \"$*\" ) >> \"$dir/calls\"\n"
                   "if [[ $1 == import-sources ]]; then echo '[]'; exit; fi\n"
                   "if [[ -f $dir/fail ]]; then cat \"$dir/fail\" >&2; exit 1; fi\n"
                   "if [[ $1 == profile && $2 == Travel ]]; then echo '{\"id\":\"p2\"}'; fi\n"
                   "if [[ -f $dir/next.json ]]; then mv \"$dir/next.json\" \"$dir/list.json\"; fi\n");
    QFile::setPermissions(command, QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner);
    return command;
}

QJsonObject space(const QString &id, const QString &name, const QString &profile, const QString &state,
                  bool visible = false) {
    return {{"id", id}, {"name", name}, {"profile", profile}, {"state", state}, {"visible", visible}, {"revision", "r" + id}};
}

QJsonObject profile(const QString &id, const QString &name) {
    return {{"id", id}, {"name", name}};
}

QByteArray listing(const QJsonArray &spaces, const QJsonArray &profiles = {profile("work", "Work")},
                   const QString &defaultProfile = {}) {
    QJsonObject result{{"spaces", spaces}, {"profiles", profiles}};
    if (!defaultProfile.isNull())
        result.insert("defaultProfile", defaultProfile);
    return QJsonDocument(result).toJson();
}

// Replaced in one step, so the command never prints half a list.
bool put(const QString &path, const QByteArray &contents) {
    QSaveFile file(path);
    return file.open(QIODevice::WriteOnly) && file.write(contents) == contents.size() && file.commit();
}

QStringList calls(const QTemporaryDir &directory) {
    QFile file(directory.filePath("calls"));
    if (!file.open(QIODevice::ReadOnly))
        return {};
    return QString::fromUtf8(file.readAll()).split('\n', Qt::SkipEmptyParts);
}

QVariantList column(const QAbstractItemModel *model, int role) {
    QVariantList values;
    for (int row = 0; row < model->rowCount(); ++row)
        values << model->index(row, 0).data(role);
    return values;
}

QString chosenSpace(QQuickItem *list) {
    auto *current = list->property("currentItem").value<QQuickItem *>();
    return current ? current->property("spaceId").toString() : QString();
}

// The real window, on a Theme, a Translator and a Backend the test made.
struct Panel {
    QQmlApplicationEngine engine;
    QStringList warnings;
    QQuickWindow *window = nullptr;

    Panel(Translator &translator, Theme &theme, Backend &backend, ImportView *importer = nullptr) {
        QObject::connect(&engine, &QQmlEngine::warnings, &engine, [this](const QList<QQmlError> &errors) {
            for (const auto &error : errors)
                warnings << error.toString();
        });
        QObject::connect(&translator, &Translator::changed, &engine, &QQmlEngine::retranslate);
        engine.rootContext()->setContextProperty("translator", &translator);
        engine.rootContext()->setContextProperty("theme", &theme);
        engine.rootContext()->setContextProperty("backend", &backend);
        if (importer)
            engine.rootContext()->setContextProperty("profileImport", importer);
        engine.load(QUrl("qrc:/Main.qml"));
        if (engine.rootObjects().isEmpty())
            return;
        auto *loaded = qobject_cast<QQuickWindow *>(engine.rootObjects().first());
        if (!loaded || !QTest::qWaitForWindowExposed(loaded))
            return;
        loaded->requestActivate();
        if (QTest::qWaitForWindowActive(loaded))
            window = loaded;
    }

    QQuickItem *find(const QString &name) const { return item(window->contentItem(), name); }
    QString text(const QString &name) const { return find(name)->property("text").toString(); }
};

QJsonObject readCatalog(const QString &path) {
    QFile file(path);
    return file.open(QIODevice::ReadOnly) ? QJsonDocument::fromJson(file.readAll()).object() : QJsonObject();
}

// The placeholders in a text, sorted: %1 to %99, and the count (%n, %Ln).
QStringList placeholders(const QString &text) {
    static const QRegularExpression placeholder("%L?(?:[1-9][0-9]?|n)");
    QStringList found;
    for (auto it = placeholder.globalMatch(text); it.hasNext();)
        found << it.next().captured();
    found.sort();
    return found;
}

// Every text the sources hand to qsTr() or tr(), and whether a call passes it
// a count. It walks the code a token at a time, so a string never hides a
// comment or the other way round, C++'s adjacent literals join, and QML's
// single quotes count. A text that isn't a literal can't be in a catalog.
QMap<QString, bool> translatables(const QString &folder, QStringList *problems) {
    QMap<QString, bool> found;
    for (const QFileInfo &info : QDir(folder).entryInfoList({"*.qml", "*.js", "*.cpp", "*.h"}, QDir::Files)) {
        QFile file(info.filePath());
        if (!file.open(QIODevice::ReadOnly))
            continue;
        const QString code = QString::fromUtf8(file.readAll());
        qsizetype i = 0;
        auto literal = [&](QString *text) {
            const QChar quote = code[i++];
            for (; i < code.size() && code[i] != quote; ++i) {
                if (code[i] == '\\' && i + 1 < code.size()) {
                    const QChar escaped = code[++i];
                    const int digits = escaped == 'u' ? 4 : escaped == 'x' ? 2 : 0;
                    bool hex = false;
                    const ushort unit = code.mid(i + 1, digits).toUShort(&hex, 16);
                    if (digits && hex) {
                        *text += QChar(unit);
                        i += digits;
                    } else {
                        *text += escaped == 'n' ? QChar('\n') : escaped == 't' ? QChar('\t') : escaped;
                    }
                } else {
                    *text += code[i];
                }
            }
            ++i;
        };
        auto skipSpace = [&] {
            while (i < code.size() && code[i].isSpace())
                ++i;
        };
        while (i < code.size()) {
            const QChar c = code[i];
            if (code.mid(i, 2) == "//") {
                i = code.indexOf('\n', i);
                if (i < 0)
                    break;
            } else if (code.mid(i, 2) == "/*") {
                i = code.indexOf("*/", i + 2);
                if (i < 0)
                    break;
                i += 2;
            } else if (c == '"' || c == '\'') {
                QString skipped;
                literal(&skipped);
            } else if (c.isLetter() || c == '_') {
                const qsizetype start = i;
                while (i < code.size() && (code[i].isLetterOrNumber() || code[i] == '_'))
                    ++i;
                const QString word = code.mid(start, i - start);
                skipSpace();
                if ((word != "qsTr" && word != "tr") || i >= code.size() || code[i] != '(')
                    continue;
                ++i;
                skipSpace();
                if (i >= code.size() || (code[i] != '"' && code[i] != '\'')) {
                    *problems << info.fileName() + ": not a literal: " + code.mid(start, 40);
                    continue;
                }
                QString text;
                do {
                    literal(&text);
                    skipSpace();
                } while (i < code.size() && code[i] == '"');
                // The arguments after the text, to the call's closing parenthesis.
                int depth = 0, commas = 0;
                while (i < code.size()) {
                    const QChar d = code[i];
                    if (d == '"' || d == '\'') {
                        QString skipped;
                        literal(&skipped);
                        continue;
                    }
                    if (d == '(' || d == '[' || d == '{')
                        ++depth;
                    else if ((d == ')' || d == ']' || d == '}') && depth-- == 0)
                        break;
                    else if (d == ',' && depth == 0)
                        ++commas;
                    ++i;
                }
                found[text] = found.value(text) || commas >= 2;
            } else {
                ++i;
            }
        }
    }
    return found;
}

} // namespace

class OmaSpacesTests : public QObject {
    Q_OBJECT

private slots:
    void initTestCase() {
        QQuickStyle::setStyle("Material");
        // An action keeps the application running until its command ends, and
        // the panel closes its window to quit. Neither may end the test run.
        QCoreApplication::setQuitLockEnabled(false);
        QGuiApplication::setQuitOnLastWindowClosed(false);
    }

    void concurrentLaunchSkipsASecondPicker() {
        QTemporaryDir directory;
        QVERIFY(directory.isValid());
        QLockFile first(directory.filePath("omaspaces-panel.lock"));
        QVERIFY(first.tryLock());
        auto environment = QProcessEnvironment::systemEnvironment();
        environment.insert("XDG_RUNTIME_DIR", directory.path());
        environment.insert("QT_QPA_PLATFORM", "offscreen");
        environment.insert("OMASPACES_CLI", fakeOmaspaces(directory.path()));
        environment.remove("OMARCHY_LOOK_SCREENSHOT");
        QProcess second;
        second.setProcessEnvironment(environment);
        second.start(QCoreApplication::applicationDirPath() + "/omaspaces-panel", {});
        QVERIFY(second.waitForFinished(3000));
        QCOMPARE(second.exitStatus(), QProcess::NormalExit);
        QCOMPARE(second.exitCode(), 0);
        QCOMPARE(lines(directory.filePath("lists")), 0);

        for (const QString &action : {QString("new"), QString("settings")}) {
            QLocalServer requests;
            QVERIFY(requests.listen(directory.filePath("omaspaces-panel." + action)));
            second.start(QCoreApplication::applicationDirPath() + "/omaspaces-panel", {"--" + action});
            QVERIFY(second.waitForFinished(3000));
            QCOMPARE(second.exitCode(), 0);
            QTRY_VERIFY(requests.hasPendingConnections());
        }
        QCOMPARE(lines(directory.filePath("lists")), 0);
    }

    void listingReadsWhatTheCommandPrints() {
        const auto listing = parseListing(
            "{\"spaces\":[{\"id\":\"123\",\"name\":\"Invoices\",\"profile\":\"work\",\"state\":\"waiting\",\"revision\":\"r0\",\"visible\":false},"
            "{\"id\":\"124\",\"name\":\"Scratch\",\"profile\":\"\",\"state\":\"kept\",\"revision\":\"r0\",\"visible\":true,\"url\":\"ignored\"}],"
            "\"profiles\":[{\"id\":\"work\",\"name\":\"Work\"}]}");
        QVERIFY(listing);
        QCOMPARE(listing->spaces.size(), 2);
        QCOMPARE(listing->spaces[0].id, QString("123"));
        QCOMPARE(listing->spaces[0].name, QString("Invoices"));
        QCOMPARE(listing->spaces[0].profile, QString("work"));
        QCOMPARE(listing->spaces[0].state, SpaceState::Waiting);
        QVERIFY(!listing->spaces[0].visible);
        QVERIFY(listing->spaces[1].profile.isEmpty());
        QCOMPARE(listing->spaces[1].state, SpaceState::Kept);
        QVERIFY(listing->spaces[1].visible);
        QCOMPARE(listing->profiles, QList<Profile>({{"work", "Work"}}));
        QCOMPARE(listing->defaultProfile, QString("work"));
    }

    void listingRefusesWhatItDoesNotKnow_data() {
        QTest::addColumn<QByteArray>("json");
        QJsonObject numbered = space("1", "Mail", "work", "agent");
        numbered["id"] = 1;
        QJsonObject unseen = space("1", "Mail", "work", "agent");
        unseen["visible"] = "no";
        QJsonObject stale = space("1", "Mail", "work", "agent");
        stale.remove("revision");
        QTest::newRow("missing revision") << listing({stale});
        QTest::newRow("not JSON") << QByteArray("spaces: none");
        QTest::newRow("no profiles") << QByteArray("{\"spaces\":[]}");
        QTest::newRow("an unknown state") << listing({space("1", "Mail", "work", "paused")});
        QTest::newRow("an id that is a number") << listing({numbered});
        QTest::newRow("visible that is no boolean") << listing({unseen});
        QTest::newRow("an id used twice") << listing({space("1", "Mail", "", "agent"), space("1", "Notes", "", "kept")});
        QTest::newRow("unknown default profile") << listing({}, {profile("work", "Work")}, "other");
        QTest::newRow("invalid default profile type") << QByteArray(R"({"spaces":[],"profiles":[],"defaultProfile":7})");
        QTest::newRow("a profile without an id") << listing({}, {profile("", "Work")});
    }

    void listingRefusesWhatItDoesNotKnow() {
        QFETCH(QByteArray, json);
        QVERIFY(!parseListing(json));
    }

    void modelListsWaitingSpacesFirstAndKeepsItsRows() {
        SpaceModel model;
        QSignalSpy resets(&model, &QAbstractItemModel::modelReset), inserted(&model, &QAbstractItemModel::rowsInserted),
            removed(&model, &QAbstractItemModel::rowsRemoved), moved(&model, &QAbstractItemModel::rowsMoved);
        model.apply(*parseListing(listing({space("1", "Mail", "work", "agent"), space("2", "Invoices", "work", "waiting"),
                                           space("3", "Notes", "", "human"), space("4", "Taxes", "gone", "waiting", true)})));
        QCOMPARE(column(&model, SpaceModel::IdRole), QVariantList({"2", "4", "3", "1"}));
        QCOMPARE(column(&model, SpaceModel::StatusRole), QVariantList({"waiting", "waiting", "human", "agent"}));
        QCOMPARE(column(&model, SpaceModel::SectionStartRole), QVariantList({true, false, true, true}));
        QCOMPARE(column(&model, SpaceModel::ProfileNameRole), QVariantList({"Work", "gone", "", "Work"}));
        QCOMPARE(column(&model, SpaceModel::OnScreenRole), QVariantList({false, true, false, false}));
        // Take is for what the agent holds, return for what the user does.
        QCOMPARE(column(&model, SpaceModel::CanTakeRole), QVariantList({true, true, false, true}));
        QCOMPARE(column(&model, SpaceModel::CanReturnRole), QVariantList({true, true, true, false}));
        QCOMPARE(model.waiting(), 2);
        QCOMPARE(inserted.count(), 4);

        // The agent now asks about Mail, and Notes was closed: one row moves
        // and one goes, and the view is never told to start over.
        model.apply(*parseListing(listing({space("1", "Mail", "work", "waiting"), space("2", "Invoices", "work", "waiting"),
                                           space("4", "Taxes", "gone", "waiting", true)})));
        QCOMPARE(column(&model, SpaceModel::IdRole), QVariantList({"1", "2", "4"}));
        QCOMPARE(column(&model, SpaceModel::SectionStartRole), QVariantList({true, false, false}));
        QCOMPARE(model.waiting(), 3);
        QCOMPARE(inserted.count(), 4);
        QCOMPARE(removed.count(), 1);
        QCOMPARE(moved.count(), 1);
        QCOMPARE(resets.count(), 0);
    }

    void backendListsThroughTheCommand() {
        QTemporaryDir dir;
        const QString command = fakeOmaspaces(dir.path());
        QVERIFY(put(dir.filePath("list.json"), listing({space("1", "Mail", "work", "agent")})));
        Backend backend(command);
        QVERIFY(!backend.loaded());
        backend.refresh();
        QTRY_VERIFY(backend.loaded());
        QCOMPARE(column(backend.spaces(), SpaceModel::NameRole), QVariantList({"Mail"}));
        QCOMPARE(backend.profiles(), QVariantList({QVariantMap{{"id", "work"}, {"name", "Work"}}}));
        QCOMPARE(backend.problem(), QString("NoProblem"));
    }

    void actionsRunTheCommandThenTheList() {
        QTemporaryDir dir;
        const QString command = fakeOmaspaces(dir.path());
        QVERIFY(put(dir.filePath("list.json"), listing({space("1", "Mail", "work", "agent")})));
        Backend backend(command);
        backend.refresh();
        QTRY_VERIFY(backend.loaded());

        QVERIFY(put(dir.filePath("next.json"), listing({space("1", "Mail", "work", "human", true)})));
        QSignalSpy activated(&backend, &Backend::browserActivated);
        backend.take("1", "r1");
        QVERIFY(backend.busy());
        // One command at a time: this one is not run.
        backend.close("1", "r1");
        QTRY_VERIFY(!backend.busy());
        QCOMPARE(calls(dir), QStringList({"take|1|r1"}));
        // The list was read again before the panel took another action.
        QCOMPARE(column(backend.spaces(), SpaceModel::StatusRole), QVariantList({"human"}));

        backend.show("1", "r1");
        QTRY_VERIFY(!backend.busy());
        backend.giveBack("1", "r1");
        QTRY_VERIFY(!backend.busy());
        backend.close("1", "r1");
        QTRY_VERIFY(!backend.busy());
        // Pass names as one argument and reject opening without a real profile.
        backend.rename("1", "Tax $(id); rm *");
        QTRY_VERIFY(!backend.busy());
        backend.open("");
        QTRY_VERIFY(!backend.busy());
        backend.open("work");
        QTRY_VERIFY(!backend.busy());
        QCOMPARE(activated.count(), 3);
        QCOMPARE(calls(dir), QStringList({"take|1|r1", "show|1|r1", "return|1|r1", "close|1|r1", "rename|1|Tax $(id); rm *", "new||work"}));
        QCOMPARE(backend.problem(), QString("NoProblem"));
    }

    void aFailedActionSaysWhy() {
        QTemporaryDir dir;
        const QString command = fakeOmaspaces(dir.path());
        QVERIFY(put(dir.filePath("list.json"), listing({space("1", "Mail", "work", "agent")})));
        QVERIFY(write(dir.filePath("fail"), "\nspace 1 is gone\nand a second line\n"));
        Backend backend(command);
        QSignalSpy activated(&backend, &Backend::browserActivated);
        backend.take("1", "r1");
        QTRY_VERIFY(!backend.busy());
        QCOMPARE(activated.count(), 0);
        QCOMPARE(backend.problem(), QString("ActionFailed"));
        QCOMPARE(backend.problemDetail(), QString("space 1 is gone"));
        // The list was still read, and a later one doesn't hide the complaint.
        QVERIFY(backend.loaded());
        const int lists = lines(dir.filePath("lists"));
        backend.refresh();
        QTRY_COMPARE(lines(dir.filePath("lists")), lists + 1);
        QTest::qWait(100);
        QCOMPARE(backend.problem(), QString("ActionFailed"));
        backend.dismissProblem();
        QCOMPARE(backend.problem(), QString("NoProblem"));
    }

    void aMissingCommandIsReported() {
        QTemporaryDir dir;
        Backend backend(dir.filePath("omaspaces"));
        backend.refresh();
        QTRY_COMPARE(backend.problem(), QString("CommandMissing"));
        QVERIFY(!backend.loaded());
        backend.take("1", "r1");
        QTRY_VERIFY(!backend.busy());
        QCOMPARE(backend.problem(), QString("CommandMissing"));
    }

    void aListItCannotReadKeepsTheLastOne() {
        QTemporaryDir dir;
        const QString command = fakeOmaspaces(dir.path());
        const QByteArray good = listing({space("1", "Mail", "work", "agent")});
        QVERIFY(put(dir.filePath("list.json"), good));
        Backend backend(command);
        backend.refresh();
        QTRY_VERIFY(backend.loaded());

        QVERIFY(put(dir.filePath("list.json"), listing({space("1", "Mail", "work", "paused")})));
        backend.refresh();
        QTRY_COMPARE(backend.problem(), QString("ListUnreadable"));
        QCOMPARE(backend.spaces()->rowCount(), 1);

        QVERIFY(QFile::remove(dir.filePath("list.json")));
        backend.refresh();
        QTRY_COMPARE(backend.problem(), QString("ListFailed"));
        QVERIFY(!backend.problemDetail().isEmpty());
        QCOMPARE(backend.spaces()->rowCount(), 1);

        // The complaint goes by itself once the list reads again.
        QVERIFY(put(dir.filePath("list.json"), good));
        backend.refresh();
        QTRY_COMPARE(backend.problem(), QString("NoProblem"));
    }

    void aSpaceOpensInAProfileMadeForIt() {
        QTemporaryDir dir;
        const QString command = fakeOmaspaces(dir.path());
        QVERIFY(put(dir.filePath("list.json"), listing({})));
        Backend backend(command);
        backend.refresh();
        QTRY_VERIFY(backend.loaded());

        QVERIFY(put(dir.filePath("next.json"), listing({}, {profile("work", "Work"), profile("p2", "Travel"), profile("p3", "Other")})));
        backend.createProfile("Travel", true);
        QTRY_VERIFY(!backend.busy());
        QCOMPARE(calls(dir), QStringList({"profile|Travel", "new||p2"}));
        QCOMPARE(backend.problem(), QString("NoProblem"));

        // A profile the command made but doesn't list can't be opened in.
        backend.createProfile("Nowhere", true);
        QTRY_VERIFY(!backend.busy());
        QCOMPARE(calls(dir).mid(2), QStringList({"profile|Nowhere"}));
        QCOMPARE(backend.problem(), QString("ProfileNotListed"));
    }

    void watchingKeepsTheListCurrent() {
        QTemporaryDir dir;
        const QString command = fakeOmaspaces(dir.path());
        QVERIFY(put(dir.filePath("list.json"), listing({space("1", "Mail", "work", "agent")})));
        const QString marker = dir.filePath("desktop.changed");
        QVERIFY(write(marker, "1"));
        Backend backend(command, marker);
        backend.setWatching(true);
        QTRY_COMPARE(backend.spaces()->rowCount(), 1);
        const int initial = lines(dir.filePath("lists"));
        QTest::qWait(2200);
        QCOMPARE(lines(dir.filePath("lists")), initial);
        QVERIFY(put(dir.filePath("list.json"), listing({space("1", "Mail", "work", "agent"), space("2", "Notes", "", "waiting")})));
        QVERIFY(write(marker, "1"));
        QTRY_COMPARE(backend.spaces()->rowCount(), 2);
        QVERIFY(put(dir.filePath("list.json"), listing({})));
        QVERIFY(put(marker, "1"));
        QTRY_COMPARE(backend.spaces()->rowCount(), 0);

        backend.setWatching(false);
        QVERIFY(write(marker, "1"));
        QTest::qWait(200);
        const int lists = lines(dir.filePath("lists"));
        QTest::qWait(200);
        QCOMPARE(lines(dir.filePath("lists")), lists);
    }

    void changesDuringAReadAreNotLost() {
        QTemporaryDir dir;
        const QString command = fakeOmaspaces(dir.path());
        const QString marker = dir.filePath("desktop.changed");
        QVERIFY(write(marker, "1"));
        QVERIFY(put(dir.filePath("list.json"), listing({})));
        QVERIFY(write(command, "#!/bin/bash\ncd \"$(dirname \"$0\")\"\ncat list.json\ntouch captured\nsleep 0.25\n"));
        Backend backend(command, marker);
        backend.setWatching(true);
        QTRY_VERIFY(QFile::exists(dir.filePath("captured")));
        QVERIFY(put(dir.filePath("list.json"), listing({space("1", "Mail", "work", "waiting")})));
        QVERIFY(write(marker, "1"));
        QTRY_COMPARE(backend.spaces()->waiting(), 1);
    }

    void textSizeFollowsDesktopAndFallsBackToTheme() {
        QTemporaryDir dir;
        QVERIFY(QDir(dir.path()).mkdir("theme"));
        QVERIFY(put(dir.filePath("theme/shell.toml"), "[font]\nbase-size = 13\n"));
        Theme theme(dir.path());
        QCOMPARE(theme.textSize(), 13);
        QVERIFY(put(dir.filePath("shell.toml"), "[font]\nbase-size = 16 # large\n"));
        QTRY_COMPARE(theme.textSize(), 16);
        QVERIFY(put(dir.filePath("shell.toml"), "[bar]\nbase-size = 20\n"));
        QTRY_COMPARE(theme.textSize(), 13);
    }

    void visibleManualSpaceComesFirstInItsGroup() {
        SpaceModel model;
        model.apply(*parseListing(listing({space("1", "Hidden", "work", "human"),
                                           space("2", "Visible", "", "human", true),
                                           space("3", "Help", "", "waiting")})));
        QCOMPARE(column(&model, SpaceModel::IdRole), QVariantList({"3", "2", "1"}));
    }

    void themeFallsBack() {
        QTemporaryDir dir;
        Theme theme(dir.path());
        QCOMPARE(theme.accent(), QColor("#FFD60A"));
        QCOMPARE(theme.accentForeground(), QColor("black"));
        QVERIFY(!theme.light());
        QCOMPARE(theme.radius(), 0);
    }

    void themeReadsThePalette() {
        QTemporaryDir dir;
        QVERIFY(QDir(dir.path()).mkpath("theme"));
        QVERIFY(write(dir.path() + "/theme/colors.toml", "mode = \"light\"\n"
                                                         "theme_type = \"dark\"\n"
                                                         "accent = \"#112233\"\n"
                                                         "bg = #fafafa # paper\n"
                                                         "foreground = '#202020'\n"
                                                         "color1 = \"#aa0000\"\n"));

        Theme theme(dir.path());
        QCOMPARE(theme.accent(), QColor("#112233"));
        QCOMPARE(theme.accentForeground(), QColor("white"));
        QCOMPARE(theme.background(), QColor("#fafafa"));
        QCOMPARE(theme.foreground(), QColor("#202020"));
        QCOMPARE(theme.colors().value("red").value<QColor>(), QColor("#aa0000"));
        QVERIFY(theme.light());
    }

    void themeAsksHyprlandAgainOnlyWhenItReloads() {
        // The fake Hyprland lives outside the theme directory, whose changes
        // the Theme also follows.
        QTemporaryDir dir, hypr;
        const QString command = fakeHyprctl(hypr.path());
        QVERIFY(write(hypr.filePath("response.json"), "{\"int\":4}"));
        QLocalServer events;
        QVERIFY(events.listen(hypr.filePath("events.sock")));

        // Once on start, and once more when the event socket connects.
        Theme theme(dir.path(), nullptr, command, events.fullServerName());
        QTRY_VERIFY(events.hasPendingConnections());
        QLocalSocket *hyprland = events.nextPendingConnection();
        QTRY_COMPARE(lines(hypr.filePath("calls")), 2);
        QTRY_COMPARE(theme.radius(), 4);

        QVERIFY(write(hypr.filePath("response.json"), "{\"int\":10}"));
        QTest::qWait(300);
        QCOMPARE(lines(hypr.filePath("calls")), 2);
        // Events arrive in pieces; only a whole configreloaded line counts.
        hyprland->write("activewindow>>kitty,~\nconfigrel");
        hyprland->flush();
        QTest::qWait(100);
        QCOMPARE(lines(hypr.filePath("calls")), 2);
        hyprland->write("oaded>>\n");
        QTRY_COMPARE(theme.radius(), 10);
        QCOMPARE(lines(hypr.filePath("calls")), 3);
    }

    void themeReachesHyprlandOnceItListens() {
        QTemporaryDir dir, hypr;
        const QString command = fakeHyprctl(hypr.path());
        QVERIFY(write(hypr.filePath("response.json"), "{\"int\":4}"));
        Theme theme(dir.path(), nullptr, command, hypr.filePath("events.sock"));
        QTRY_COMPARE(theme.radius(), 4);

        QVERIFY(write(hypr.filePath("response.json"), "{\"int\":8}"));
        QLocalServer events;
        QVERIFY(events.listen(hypr.filePath("events.sock")));
        QTRY_VERIFY_WITH_TIMEOUT(events.hasPendingConnections(), 5000);
        QTRY_COMPARE(theme.radius(), 8);
    }

    void translatorFallsBackToEnglish() {
        QTemporaryDir dir;
        Translator translator(dir.path() + "/language", dir.path());
        QCOMPARE(translator.language(), QString("en"));
        QVERIFY(translator.translate("Main", "Save").isNull());
    }

    void translatorFollowsTheLanguageFile() {
        QTemporaryDir dir;
        QVERIFY(write(dir.path() + "/language", "pt-BR\n"));
        QVERIFY(write(dir.path() + "/pt.json", R"({"Save": "Guardar", "Open": "Abrir"})"));
        QVERIFY(write(dir.path() + "/pt-BR.json", R"({"Save": "Salvar"})"));

        Translator translator(dir.path() + "/language", dir.path());
        QCOMPARE(translator.language(), QString("pt-BR"));
        QCOMPARE(translator.translate("Main", "Save"), QString("Salvar"));
        QCOMPARE(translator.translate("Main", "Open"), QString("Abrir"));
        QVERIFY(translator.translate("Main", "Quit").isNull());
    }

    void translatorSeesAFirstPick() {
        // Before the first pick there is no ~/.config/omarchy to watch.
        QTemporaryDir dir;
        QVERIFY(write(dir.path() + "/da.json", R"({"Save": "Gem"})"));
        Translator translator(dir.path() + "/omarchy/language", dir.path());
        QVERIFY(QDir(dir.path()).mkpath("omarchy"));
        QVERIFY(write(dir.path() + "/omarchy/language", "da\n"));
        QTRY_COMPARE(translator.translate("Main", "Save"), QString("Gem"));
    }

    void translatorPicksPluralForms() {
        QTemporaryDir dir;
        QVERIFY(write(dir.path() + "/language", "ru\n"));
        QVERIFY(write(dir.path() + "/en.json", R"({"%n clips": {"one": "%n clip", "other": "%n clips"},
                                                   "%n files": {"one": "%n file", "other": "%n files"}})"));
        QVERIFY(write(dir.path() + "/ru.json", R"({"%n clips": {"one": "%n клип", "few": "%n клипа", "many": "%n клипов", "other": "%n клипа"}})"));

        Translator translator(dir.path() + "/language", dir.path());
        QCOMPARE(translator.translate("Main", "%n clips", nullptr, 21), QString("%n клип"));
        QCOMPARE(translator.translate("Main", "%n clips", nullptr, 22), QString("%n клипа"));
        QCOMPARE(translator.translate("Main", "%n clips", nullptr, 25), QString("%n клипов"));
        // An untranslated counted string falls back to English, with English rules.
        QCOMPARE(translator.translate("Main", "%n files", nullptr, 21), QString("%n files"));
    }

    void englishCatalogListsEveryString() {
        // en.json is what translators work from: every text the sources
        // translate is in it, as itself or, when counted, as its English
        // plural forms, and nothing else is.
        const QString sources = QFileInfo(QFINDTESTDATA("../src/Main.qml")).absolutePath();
        QStringList problems;
        const QMap<QString, bool> used = translatables(sources, &problems);
        const QJsonObject english = readCatalog(sources + "/i18n/en.json");
        for (auto it = used.begin(); it != used.end(); ++it) {
            const QJsonValue value = english.value(it.key());
            if (value.isUndefined())
                problems << "missing from en.json: " + it.key();
            else if (it.value() && (value.toObject().keys() != QStringList{"one", "other"}
                                    || value.toObject().value("other").toString() != it.key()))
                problems << "counted, so needs its one and other forms: " + it.key();
            else if (!it.value() && value.toString() != it.key())
                problems << "should be itself: " + it.key();
        }
        for (const QString &key : english.keys())
            if (!used.contains(key))
                problems << "in en.json but no source translates it: " + key;
        QVERIFY2(problems.isEmpty(), qPrintable(problems.join('\n')));
    }

    void catalogsMatchTheEnglishOne() {
        // A catalog may lack a string (it shows in English meanwhile), but what
        // it has translates something in en.json, with the same placeholders,
        // and a counted string has every form its language uses.
        const QString folder = QFileInfo(QFINDTESTDATA("../src/i18n/en.json")).absolutePath();
        const QJsonObject english = readCatalog(folder + "/en.json");
        QStringList problems;
        for (const QFileInfo &file : QDir(folder).entryInfoList({"*.json"}, QDir::Files)) {
            const QString code = file.completeBaseName();
            const QJsonObject catalog = readCatalog(file.filePath());
            if (catalog.isEmpty())
                problems << code + ": not a JSON object, or empty";
            // Some languages reach a form only at a million ("many" in French).
            QSet<QString> categories{"other", Translator::pluralCategory(code, 1000000)};
            for (long long n = 0; n <= 1000; ++n)
                categories << Translator::pluralCategory(code, n);
            for (auto it = catalog.begin(); it != catalog.end(); ++it) {
                const QString where = code + ": " + it.key() + ": ";
                const QJsonValue source = english.value(it.key());
                if (source.isUndefined()) {
                    problems << where + "not in en.json";
                } else if (source.isString()) {
                    if (!it.value().isString() || it.value().toString().isEmpty())
                        problems << where + "needs a translation";
                    else if (placeholders(it.value().toString()) != placeholders(it.key()))
                        problems << where + "has other placeholders than the English";
                } else {
                    const QJsonObject forms = it.value().toObject();
                    const QStringList wanted = placeholders(source.toObject().value("other").toString());
                    for (const QString &category : categories)
                        if (forms.value(category).toString().isEmpty())
                            problems << where + "needs its " + category + " form";
                    // A form other than "other" may say its number in words.
                    for (auto form = forms.begin(); form != forms.end(); ++form) {
                        const QStringList has = placeholders(form.value().toString());
                        QStringList needed = wanted;
                        if (form.key() != "other")
                            needed.removeIf([&](const QString &p) { return p.endsWith('n') && !has.contains(p); });
                        if (has != needed)
                            problems << where + form.key() + " has other placeholders than the English";
                    }
                }
            }
        }
        QVERIFY2(problems.isEmpty(), qPrintable(problems.join('\n')));
    }

    void windowPicksAndActsFromTheKeyboard() {
        // A temp language, theme and command, so the test never depends on the desktop's.
        QTemporaryDir dir;
        const QString command = fakeOmaspaces(dir.path());
        QVERIFY(put(dir.filePath("list.json"), listing({space("1", "Mail", "work", "agent"), space("2", "Invoices", "work", "waiting", true),
                                                        space("3", "Notes", "", "human")})));
        Translator translator(dir.path() + "/language");
        QCoreApplication::installTranslator(&translator);
        Theme theme(dir.path());
        Backend backend(command, dir.filePath("list.json"));
        Panel panel(translator, theme, backend);
        QVERIFY(panel.window);
        auto *window = panel.window;

        // The window keeps the list current by itself. The space that waits
        // is listed first, so it is the one chosen.
        auto *list = panel.find("list");
        QVERIFY(list);
        QTRY_COMPARE(list->property("count").toInt(), 3);
        QCOMPARE(panel.text("summary"), QString("1 space is waiting for you"));
        QCOMPARE(chosenSpace(list), QString("2"));
        QCOMPARE(list->property("currentItem").value<QQuickItem *>()->property("onScreen").toBool(), true);
        QCOMPARE(panel.text("primaryButton"), QString("Take over"));
        // The caption reads on the accent: black on the fallback yellow.
        QCOMPARE(panel.find("primaryButton")->property("ink").value<QColor>(), theme.accentForeground());

        QTest::keyClick(window, Qt::Key_Down);
        QCOMPARE(chosenSpace(list), QString("3"));
        QCOMPARE(panel.text("primaryButton"), QString("Show"));
        QVERIFY(panel.find("returnButton")->property("visible").toBool());

        // A refresh that adds a space and moves another leaves the choice where it was.
        QVERIFY(put(dir.filePath("list.json"), listing({space("4", "Bank", "", "agent"), space("1", "Mail", "work", "waiting"),
                                                        space("2", "Invoices", "work", "waiting"), space("3", "Notes", "", "human")})));
        QTRY_COMPARE(list->property("count").toInt(), 4);
        QCOMPARE(chosenSpace(list), QString("3"));
        QCOMPARE(panel.text("summary"), QString("2 spaces are waiting for you"));

        QTest::keyClick(window, Qt::Key_Space);
        QTRY_COMPARE(calls(dir), QStringList({"show|3|r3"}));
        QTRY_VERIFY(!backend.busy());
        QTest::keyClick(window, Qt::Key_R);
        QTRY_COMPARE(calls(dir), QStringList({"show|3|r3", "return|3|r3"}));
        QTRY_VERIFY(!backend.busy());

        // Closing asks first, and Escape answers no.
        auto *closeDialog = window->findChild<QObject *>("closeDialog");
        QVERIFY(closeDialog);
        QTest::keyClick(window, Qt::Key_Delete);
        QTRY_VERIFY(closeDialog->property("opened").toBool());
        QTest::keyClick(window, Qt::Key_Escape);
        QTRY_VERIFY(!closeDialog->property("visible").toBool());
        QCOMPARE(calls(dir).size(), 2);
        QVERIFY(window->isVisible());
        QTest::keyClick(window, Qt::Key_Delete);
        QTRY_VERIFY(closeDialog->property("opened").toBool());
        QTest::keyClick(window, Qt::Key_Return);
        QTRY_COMPARE(calls(dir).size(), 3);
        QCOMPARE(calls(dir).last(), QString("close|3|r3"));
        QTRY_VERIFY(!backend.busy());
        QTRY_VERIFY(!closeDialog->property("visible").toBool());

        // The first listed profile is used when the CLI omits the default.
        auto *newDialog = window->findChild<QObject *>("newDialog");
        QVERIFY(newDialog);
        QTest::keyClick(window, Qt::Key_N);
        QTRY_VERIFY(newDialog->property("opened").toBool());
        QTRY_VERIFY(panel.find("profileBox")->hasActiveFocus());
        QVERIFY(!panel.find("spaceName"));
        QVERIFY(!panel.find("profileName")->isVisible());
        QTest::keyClick(window, Qt::Key_Return);
        QTRY_COMPARE(calls(dir).size(), 4);
        QCOMPARE(calls(dir).last(), QString("new||work"));
        QTRY_VERIFY(!backend.busy());
        QTRY_VERIFY(!newDialog->property("visible").toBool());

        QTest::keyClick(window, Qt::Key_F2);
        QTRY_VERIFY(newDialog->property("opened").toBool());
        auto *spaceName = panel.find("editedName");
        QVERIFY(spaceName);
        QTRY_VERIFY(spaceName->hasActiveFocus());
        QCOMPARE(spaceName->property("selectedText").toString(), "Notes");
        QTest::keyClick(window, Qt::Key_Backspace);
        QTest::keyClick(window, Qt::Key_Return);
        QVERIFY(newDialog->property("opened").toBool());
        for (const char letter : QByteArray("Night trains"))
            QTest::keyClick(window, letter);
        QCOMPARE(spaceName->property("text").toString(), QString("Night trains"));
        QTest::keyClick(window, Qt::Key_Return);
        QTRY_COMPARE(calls(dir).size(), 5);
        QCOMPARE(calls(dir).last(), QString("rename|3|Night trains"));
        QTRY_VERIFY(!backend.busy());
        QTRY_VERIFY(!newDialog->property("visible").toBool());

        // The mouse: a click chooses a space, and the button acts on it.
        QQuickItem *mail = nullptr;
        for (auto *row : list->property("contentItem").value<QQuickItem *>()->childItems())
            if (row->property("spaceId").toString() == "1")
                mail = row;
        QVERIFY(mail);
        QTest::mouseClick(window, Qt::LeftButton, {}, mail->mapToScene({mail->width() / 2, mail->height() - 20}).toPoint());
        QCOMPARE(chosenSpace(list), QString("1"));
        auto *primary = panel.find("primaryButton");
        QTest::mouseClick(window, Qt::LeftButton, {}, primary->mapToScene({primary->width() / 2, primary->height() / 2}).toPoint());
        QTRY_COMPARE(calls(dir).size(), 6);
        QCOMPARE(calls(dir).last(), QString("take|1|r1"));
        QTRY_VERIFY(!backend.busy());

        // A command that fails says so in the window; Escape puts that away
        // before it closes anything.
        QVERIFY(write(dir.filePath("fail"), "space 1 is busy\n"));
        QTest::keyClick(window, Qt::Key_Return);
        auto *problem = panel.find("problem");
        QTRY_VERIFY(problem->property("visible").toBool());
        QCOMPARE(panel.text("problemText"), QString("That didn't work: space 1 is busy"));
        QTRY_VERIFY(!backend.busy());
        QTest::keyClick(window, Qt::Key_Escape);
        QVERIFY(!problem->property("visible").toBool());
        QVERIFY(window->isVisible());

        auto *help = window->findChild<QObject *>("help");
        QTest::keyClick(window, '?');
        QTRY_VERIFY(help->property("opened").toBool());
        // A Material popup animates out: `opened` drops at once, `visible` after.
        QTest::keyClick(window, Qt::Key_Escape);
        QTRY_VERIFY(!help->property("visible").toBool());

        QTest::keyClick(window, Qt::Key_Q);
        QTRY_VERIFY(!window->isVisible());
        // Nothing is asked for once the window is gone.
        QVERIFY(!backend.watching());

        QVERIFY2(panel.warnings.isEmpty(), qPrintable(panel.warnings.join('\n')));
        QCoreApplication::removeTranslator(&translator);
    }

    void opensAlongsideInEveryState() {
        QTemporaryDir dir;
        const QString command = fakeOmaspaces(dir.path());
        QVERIFY(put(dir.filePath("list.json"), listing({space("1", "Mail", "work", "waiting"),
                                                      space("2", "Notes", "work", "human", true),
                                                      space("3", "Docs", "work", "agent"),
                                                      space("4", "Search", "work", "kept")})));
        QVERIFY(write(dir.filePath("language"), "pl\n"));
        Translator translator(dir.path() + "/language");
        QCoreApplication::installTranslator(&translator);
        Theme theme(dir.path());
        Backend backend(command);
        QSignalSpy activated(&backend, &Backend::browserActivated);
        Panel panel(translator, theme, backend);
        auto *window = panel.window;
        QVERIFY(window);
        window->resize(window->minimumSize());
        auto *button = panel.find("openWindowButton");
        QVERIFY(button);
        QTRY_VERIFY(button->isVisible());
        QCOMPARE(panel.text("openWindowButton"), QString("Otwórz obok"));
        QCOMPARE(button->property("keys").toString(), QString("W"));
        QTRY_VERIFY(button->width() >= button->implicitWidth() - 1);
        auto *list = panel.find("list");
        QVERIFY(list);
        QTRY_VERIFY(list->height() >= window->height() / 2);
        for (int i = 1; i <= 4; ++i) {
            if (i > 1)
                QTest::keyClick(window, Qt::Key_Down);
            QCOMPARE(chosenSpace(list), QString::number(i));
            QTRY_VERIFY(button->isVisible() && button->isEnabled());
            if (i % 2)
                QTest::keyClick(window, Qt::Key_W);
            else
                QTest::mouseClick(window, Qt::LeftButton, {}, button->mapToScene(button->boundingRect().center()).toPoint());
            QTRY_COMPARE(activated.count(), i);
            QTRY_VERIFY(!backend.busy());
            QCOMPARE(calls(dir).last(), QString("openWindow|%1|r%1").arg(i));
        }
        QCOMPARE(calls(dir).size(), 4);
        QVERIFY2(panel.warnings.isEmpty(), qPrintable(panel.warnings.join('\n')));
        QCoreApplication::removeTranslator(&translator);
    }

    void firstLaunchStartsWithAFocusedProfileName() {
        QTemporaryDir dir;
        const QString command = fakeOmaspaces(dir.path());
        QVERIFY(put(dir.filePath("list.json"), listing({}, {}, "")));
        Translator translator(dir.path() + "/language");
        Theme theme(dir.path());
        Backend backend(command);
        Panel panel(translator, theme, backend);
        auto *window = panel.window;
        QVERIFY(window);
        auto *dialog = window->findChild<QObject *>("newDialog");
        QTRY_VERIFY(dialog && dialog->property("opened").toBool());
        auto *field = panel.find("profileName");
        QTRY_VERIFY(field && field->hasActiveFocus());
        QVERIFY(!panel.find("profileBox")->isVisible());
        QVERIFY(!panel.find("openButton")->isEnabled());
        QTest::keyClick(window, Qt::Key_Return);
        QVERIFY(calls(dir).isEmpty());
        for (const char letter : QByteArray("Travel"))
            QTest::keyClick(window, letter);
        QVERIFY(put(dir.filePath("next.json"), listing({}, {profile("p2", "Travel")}, "p2")));
        QTest::keyClick(window, Qt::Key_Return);
        QTRY_COMPARE(calls(dir), QStringList({"profile|Travel", "new||p2"}));
        QTRY_VERIFY(!backend.busy());
        QCOMPARE(backend.defaultProfile(), "p2");
        QVERIFY2(panel.warnings.isEmpty(), qPrintable(panel.warnings.join('\n')));
    }

    void firstLaunchCanSwitchToImportAndBackWithoutCreatingAProfile() {
        QTemporaryDir dir;
        const QString command = fakeOmaspaces(dir.path());
        QVERIFY(put(dir.filePath("list.json"), listing({}, {}, "")));
        Translator translator(dir.path() + "/language");
        Theme theme(dir.path());
        Backend backend(command);
        ImportView importer(command);
        Panel panel(translator, theme, backend, &importer);
        auto *window = panel.window;
        QVERIFY(window);
        auto *dialog = window->findChild<QObject *>("newDialog");
        QTRY_VERIFY(dialog && dialog->property("opened").toBool());
        auto *button = panel.find("firstImportButton");
        QVERIFY(button && button->isVisible());
        QTest::mouseClick(window, Qt::LeftButton, {}, button->mapToScene(button->boundingRect().center()).toPoint());
        QTRY_COMPARE(calls(dir), QStringList({"import-sources"}));
        QTRY_VERIFY(!importer.busy());
        QTRY_VERIFY(panel.find("profileSettings")->isVisible());
        QVERIFY(!panel.find("chromeSettingsButton")->isEnabled());
        const auto initialReads = lines(dir.filePath("lists"));
        QTest::keyClick(window, Qt::Key_Escape);
        QTRY_VERIFY(!window->property("asking").toBool());
        QTRY_VERIFY(lines(dir.filePath("lists")) > initialReads);
        QVERIFY(panel.find("importButton")->isEnabled());
        QCOMPARE(calls(dir), QStringList({"import-sources"}));
        QVERIFY2(panel.warnings.isEmpty(), qPrintable(panel.warnings.join('\n')));
    }

    void iconScalesInThePickerAndLauncher() {
        QIcon mark(":/omaspaces-panel.svg");
        for (int size : {16, 24, 32, 48, 128}) {
            const QImage image = mark.pixmap(size, size).toImage();
            QVERIFY(!image.isNull());
            QCOMPARE(image.pixelColor(0, 0).alpha(), 0);
            const auto center = image.pixelColor(image.width() / 2, image.height() / 2);
            QVERIFY(center.alpha() == 255 && center.green() > center.red());
        }
    }

    void emailHintIsLocalAndHiddenUntilRequested() {
        QTemporaryDir dir;
        const QString command = fakeOmaspaces(dir.path());
        const auto marker = dir.filePath("desktop.changed");
        const auto hint = dir.filePath("profiles/home/email-hint.txt");
        QVERIFY(QDir().mkpath(dir.filePath("profiles/home")));
        QVERIFY(QDir().mkpath(dir.filePath("profiles/work")));
        QVERIFY(write(marker, ""));
        QVERIFY(write(hint, "home+qa@example.org"));
        QVERIFY(QFile::setPermissions(hint, QFile::ReadOwner | QFile::WriteOwner));
        QVERIFY(QFile::link(hint, dir.filePath("profiles/work/email-hint.txt")));
        QVERIFY(put(dir.filePath("list.json"), listing({}, {profile("home", "Home"), profile("work", "Work")}, "home")));
        Translator translator(dir.filePath("language"));
        Theme theme(dir.path());
        Backend backend(command, marker);
        Panel panel(translator, theme, backend);
        auto *window = panel.window;
        QVERIFY(window);
        window->resize(410, 420);
        QTRY_VERIFY(backend.loaded());
        QVERIFY(backend.loginHint("../home").isEmpty());
        QVERIFY(backend.loginHint("work").isEmpty());
        QVERIFY(!backend.hasLoginHint("work"));
        QVERIFY(!backend.hasLoginHint("missing"));
        QVERIFY(!QJsonArray::fromVariantList(backend.profiles()).first().toObject().contains("email"));
        QTest::keyClick(window, Qt::Key_Comma, Qt::ControlModifier);
        const auto click = [&](const char *name) {
            auto *button = panel.find(name);
            QVERIFY(button && button->isVisible() && button->isEnabled());
            QVERIFY(!window->grabWindow().isNull());
            QTest::mouseClick(window, Qt::LeftButton, {}, button->mapToScene(button->boundingRect().center()).toPoint());
        };
        QTRY_VERIFY(panel.find("showEmailHint")->isVisible());
        QVERIFY(panel.text("emailHintText").isEmpty());
        click("showEmailHint");
        QTRY_COMPARE(panel.text("emailHintText"), "home+qa@example.org");
        if (QGuiApplication::platformName() == "offscreen") {
            click("copyEmailHint");
            QCOMPARE(QGuiApplication::clipboard()->text(), "home+qa@example.org");
            QGuiApplication::clipboard()->clear();
        }
        click("hideEmailHint");
        QVERIFY(panel.text("emailHintText").isEmpty());
        click("showEmailHint");
        QTest::keyClick(window, Qt::Key_Down);
        QTRY_VERIFY(panel.text("emailHintText").isEmpty());
        QVERIFY(!panel.find("showEmailHint")->isVisible());
        QTest::keyClick(window, Qt::Key_Up);
        click("showEmailHint");
        QTest::keyClick(window, Qt::Key_Escape);
        QTRY_VERIFY(panel.text("emailHintText").isEmpty());
        QVERIFY(QFile::setPermissions(hint, QFile::ReadOwner | QFile::ReadGroup | QFile::WriteOwner));
        QVERIFY(backend.loginHint("home").isEmpty());
        QVERIFY(write(hint, "user@example.org\nother@example.org"));
        QVERIFY(QFile::setPermissions(hint, QFile::ReadOwner | QFile::WriteOwner));
        QVERIFY(backend.loginHint("home").isEmpty());
        QVERIFY2(panel.warnings.isEmpty(), qPrintable(panel.warnings.join('\n')));
    }

    void settingsManageProfilesByIdAndKeepTheDefaultUntilExplicitlyChanged() {
        QTemporaryDir dir;
        const QString command = fakeOmaspaces(dir.path());
        const QJsonArray initial{profile("work", "Work"), profile("home", "Home")};
        QVERIFY(put(dir.filePath("list.json"), listing({}, initial, "home")));
        Translator translator(dir.path() + "/language");
        Theme theme(dir.path());
        Backend backend(command);
        QSignalSpy activated(&backend, &Backend::browserActivated);
        Panel panel(translator, theme, backend);
        auto *window = panel.window;
        QVERIFY(window);
        window->resize(410, 420);
        QTRY_VERIFY(backend.loaded());
        const auto click = [&](const char *name) {
            auto *button = panel.find(name);
            QVERIFY(button && button->isVisible() && button->isEnabled());
            // A resize or a StackLayout switch is polished on the next frame.
            QVERIFY(!window->grabWindow().isNull());
            QTest::mouseClick(window, Qt::LeftButton, {}, button->mapToScene(button->boundingRect().center()).toPoint());
        };
        auto *settings = panel.find("profileSettings");
        auto *profiles = panel.find("profilesList");
        QVERIFY(settings && profiles && !settings->isVisible());
        QTest::keyClick(window, Qt::Key_Comma, Qt::ControlModifier);
        QTRY_VERIFY(settings->isVisible());
        QTRY_COMPARE(profiles->property("currentIndex").toInt(), 1);
        QVERIFY(!panel.find("defaultProfileButton")->isEnabled());
        QTest::keyClick(window, Qt::Key_Up);
        QTRY_COMPARE(profiles->property("currentIndex").toInt(), 0);
        QVERIFY(put(dir.filePath("next.json"), listing({}, initial, "work")));
        click("defaultProfileButton");
        QTRY_COMPARE(backend.defaultProfile(), "work");
        QCOMPARE(calls(dir), QStringList({"profile-default|work"}));

        auto *dialog = window->findChild<QObject *>("newDialog");
        QTest::keyClick(window, Qt::Key_N);
        QTRY_VERIFY(dialog && dialog->property("opened").toBool());
        QTRY_VERIFY(panel.find("profileName")->hasActiveFocus());
        for (const char letter : QByteArray("Travel"))
            QTest::keyClick(window, letter);
        QVERIFY(put(dir.filePath("next.json"), listing({}, {initial[0], initial[1], profile("p2", "Travel")}, "work")));
        QTest::keyClick(window, Qt::Key_Return);
        QTRY_VERIFY(!dialog->property("visible").toBool() && !backend.busy());
        QTRY_COMPARE(profiles->property("currentIndex").toInt(), 2);
        QCOMPARE(calls(dir).last(), "profile|Travel");
        QCOMPARE(activated.count(), 0);

        QTest::keyClick(window, Qt::Key_F2);
        QTRY_VERIFY(dialog->property("opened").toBool());
        QCOMPARE(panel.text("editedName"), "Travel");
        for (const char letter : QByteArray("Abroad"))
            QTest::keyClick(window, letter);
        QVERIFY(put(dir.filePath("next.json"), listing({}, {profile("p2", "Abroad"), initial[0], initial[1]}, "work")));
        QTest::keyClick(window, Qt::Key_Return);
        QTRY_VERIFY(!dialog->property("visible").toBool() && !backend.busy());
        QTRY_COMPARE(profiles->property("currentIndex").toInt(), 0);
        QCOMPARE(calls(dir).last(), "profile-rename|p2|Abroad");
        QVERIFY(panel.text("chromeSettingsButton").contains("Abroad"));
        panel.find("chromeSettingsButton")->forceActiveFocus(Qt::TabFocusReason);
        QTest::keyClick(window, Qt::Key_Return);
        QTRY_COMPARE(activated.count(), 1);
        QTRY_VERIFY(!backend.busy());
        QCOMPARE(calls(dir).last(), "chrome-settings|p2");
        click("profileOpenButton");
        QTRY_COMPARE(activated.count(), 2);
        QTRY_VERIFY(!backend.busy());
        QCOMPARE(calls(dir).last(), "new||p2");
        QCOMPARE(backend.defaultProfile(), "work");
        QCOMPARE(calls(dir).size(), 5);

        QTest::keyClick(window, Qt::Key_Escape);
        QTRY_VERIFY(!settings->isVisible());
        click("settingsButton");
        QTRY_VERIFY(settings->isVisible());
        QTRY_COMPARE(profiles->property("currentIndex").toInt(), 1);
        click("backButton");
        QTRY_VERIFY(!settings->isVisible());
        QVERIFY2(panel.warnings.isEmpty(), qPrintable(panel.warnings.join('\n')));
    }

    void profileMenuCoversWhatIsBehindItAndKeepsKeyboardControl() {
        QTemporaryDir dir;
        const QString command = fakeOmaspaces(dir.path());
        QVERIFY(put(dir.filePath("list.json"), listing({space("1", "Space 1", "", "human")},
                                                      {profile("home", "Dom"), profile("work", "Praca")}, "work")));
        QVERIFY(write(dir.filePath("language"), "pl\n"));
        QVERIFY(QDir(dir.path()).mkdir("theme"));
        QVERIFY(write(dir.filePath("theme/colors.toml"),
                      "background=\"#111c18\"\nforeground=\"#c1c497\"\naccent=\"#509475\"\nselection=\"#32473b\"\n"));
        Translator translator(dir.path() + "/language");
        QCoreApplication::installTranslator(&translator);
        Theme theme(dir.path());
        Backend backend(command);
        Panel panel(translator, theme, backend);
        auto *window = panel.window;
        QVERIFY(window);
        QTRY_VERIFY(backend.loaded());
        QTest::keyClick(window, Qt::Key_N);
        auto *dialog = window->findChild<QObject *>("newDialog");
        QTRY_VERIFY(dialog->property("opened").toBool());
        auto *box = panel.find("profileBox");
        QVERIFY(box);
        auto *menu = box->property("popup").value<QObject *>();
        QVERIFY(menu);
        QTest::mouseClick(window, Qt::LeftButton, {}, box->mapToScene({box->width() / 2, box->height() / 2}).toPoint());
        QTRY_VERIFY(menu->property("opened").toBool());
        auto *list = menu->property("contentItem").value<QQuickItem *>();
        QVERIFY(list);
        QTRY_COMPARE(list->property("count").toInt(), 3);
        QCOMPARE(box->property("currentText").toString(), "Praca");
        const auto image = window->grabWindow();
        QVERIFY(!image.isNull());
        if (qEnvironmentVariableIsSet("OMASPACES_TEST_MENU_SHOT"))
            QVERIFY(image.save(qEnvironmentVariable("OMASPACES_TEST_MENU_SHOT")));
        const auto menuRect = list->mapRectToScene(list->boundingRect());
        QVERIFY(menuRect.bottom() <= window->height());
        const auto point = menuRect.bottomRight() - QPointF(24, 12);
        QCOMPARE(image.pixelColor((point * image.devicePixelRatio()).toPoint()), theme.background());
        QTest::keyClick(window, Qt::Key_Up);
        QTest::keyClick(window, Qt::Key_Return);
        QTRY_VERIFY(!menu->property("visible").toBool());
        QCOMPARE(box->property("currentText").toString(), "Dom");
        auto *sharing = panel.find("profileSharing");
        QVERIFY(sharing && sharing->isVisible());
        QVERIFY(sharing->mapRectToScene(sharing->boundingRect()).bottom() <= window->height());
        QVERIFY(calls(dir).isEmpty());
        QTest::keyClick(window, Qt::Key_Return);
        QTRY_COMPARE(calls(dir), QStringList({"new||home"}));
        QTRY_VERIFY(!backend.busy());
        QTRY_VERIFY(!dialog->property("visible").toBool());

        QVERIFY(QMetaObject::invokeMethod(window, "requestNewSpace"));
        QTRY_VERIFY(dialog->property("opened").toBool());
        QCOMPARE(box->property("currentText").toString(), "Praca");
        QTest::keyClick(window, Qt::Key_Space);
        QTRY_VERIFY(menu->property("opened").toBool());
        QTest::keyClick(window, Qt::Key_Escape);
        QTRY_VERIFY(!menu->property("visible").toBool());
        QVERIFY(dialog->property("opened").toBool());
        QTest::keyClick(window, Qt::Key_Space);
        QTRY_VERIFY(menu->property("opened").toBool());
        const auto lastChoice = list->mapToScene({list->width() / 2, list->height() - 12}).toPoint();
        QTest::mouseClick(window, Qt::LeftButton, {}, lastChoice);
        QTRY_VERIFY(!menu->property("visible").toBool());
        auto *profileName = panel.find("profileName");
        QVERIFY(profileName);
        QTRY_VERIFY(profileName->hasActiveFocus());
        QVERIFY(!panel.find("openButton")->isEnabled());
        for (const char letter : QByteArray("Travel"))
            QTest::keyClick(window, letter);
        QVERIFY(put(dir.filePath("next.json"), listing({}, {profile("p2", "Travel")})));
        QTest::keyClick(window, Qt::Key_Return);
        QTRY_COMPARE(calls(dir), QStringList({"new||home", "profile|Travel", "new||p2"}));
        QTRY_VERIFY(!backend.busy());
        QVERIFY2(panel.warnings.isEmpty(), qPrintable(panel.warnings.join('\n')));
        QCoreApplication::removeTranslator(&translator);
    }

    void windowSpeaksPolishAndFollowsAChangeOfLanguage() {
        QTemporaryDir dir;
        const QString command = fakeOmaspaces(dir.path());
        QVERIFY(put(dir.filePath("list.json"), listing({space("1", "Mail", "", "waiting"), space("2", "Invoices", "work", "waiting", true)})));
        QVERIFY(write(dir.filePath("language"), "pl\n"));
        Translator translator(dir.path() + "/language");
        QCoreApplication::installTranslator(&translator);
        Theme theme(dir.path());
        Backend backend(command, dir.filePath("list.json"));
        Panel panel(translator, theme, backend);
        QVERIFY(panel.window);

        auto *list = panel.find("list");
        QTRY_COMPARE(list->property("count").toInt(), 2);
        QCOMPARE(panel.text("summary"), QString("2 przestrzenie czekają na Ciebie"));
        QCOMPARE(panel.text("primaryButton"), QString("Przejmij"));
        QCOMPARE(panel.text("newButton"), QString("Nowa przestrzeń"));
        QCOMPARE(list->property("currentItem").value<QQuickItem *>()->property("profileLabel").toString(), QString("Tymczasowa"));

        QVERIFY(write(dir.filePath("language"), "en\n"));
        QTRY_COMPARE(panel.text("summary"), QString("2 spaces are waiting for you"));
        QCOMPARE(panel.text("primaryButton"), QString("Take over"));

        QVERIFY2(panel.warnings.isEmpty(), qPrintable(panel.warnings.join('\n')));
        QCoreApplication::removeTranslator(&translator);
    }
};

QTEST_MAIN(OmaSpacesTests)
#include "omaspaces-panel_tests.moc"
