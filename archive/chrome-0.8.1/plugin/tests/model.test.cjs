const assert = require("node:assert/strict")
const fs = require("node:fs")
const path = require("node:path")
const vm = require("node:vm")
const test = require("node:test")

const root = path.join(__dirname, "..")
const read = file => fs.readFileSync(path.join(root, file), "utf8")
const model = vm.runInNewContext(read("Model.js").replace(".pragma library", "") +
    "\n({ parseSummary, total, KINDS, roster, belongs, shown, controlAction, switchBounds, obscuresSwitch })")
const plain = value => JSON.parse(JSON.stringify(value))

test("a summary parses to its four counts and drops everything else", () => {
    const counts = model.parseSummary('{"agent":2,"waiting":1,"human":0,"kept":3,"name":"<b>secret</b>"}\n')
    assert.deepEqual(plain(counts), { waiting: 1, agent: 2, human: 0, kept: 3 })
    assert.equal(model.total(counts), 6)
})

test("anything but four whole non-negative counts is no status", () => {
    const bad = ["", "not json", "null", "[]", "42", '{"agent":1}',
        '{"agent":-1,"waiting":0,"human":0,"kept":0}',
        '{"agent":1.5,"waiting":0,"human":0,"kept":0}',
        '{"agent":"1","waiting":0,"human":0,"kept":0}',
        '{"agent":null,"waiting":0,"human":0,"kept":0}',
        '{"agent":1e999,"waiting":0,"human":0,"kept":0}',
        '{"agent":0,"waiting":0,"human":0,"kept":0,"pad":"' + "x".repeat(300) + '"}']
    for (const raw of bad) assert.equal(model.parseSummary(raw), null, raw.slice(0, 60))
    assert.equal(model.total(null), 0)
})

test("counts are capped", () => {
    assert.equal(model.parseSummary('{"agent":0,"waiting":123456,"human":0,"kept":0}').waiting, 999)
})

test("the widget shows only counts and its own strings, and acts only on a left click", () => {
    const qml = read("BarWidget.qml")
    assert.doesNotMatch(qml, /\bText \{/)
    assert.deepEqual(qml.match(/bar\.run\([^)]*\)/g), ['bar.run("omaspaces panel")'])
    assert.match(qml, /mouseButton !== Qt\.LeftButton \|\| !root\.bar\) return/)
    assert.deepEqual(qml.match(/command: \[[^\]]*\]/g), ['command: ["omaspaces", "summary"]'])
    assert.doesNotMatch(qml, /repeat: true/)
})

const space = { id: "9007199254740993", pid: 123, name: "Space 1", profileName: "Work",
    revision: "a/2/user", state: "human", tabs: 2, pinned: false }
const win = { pid: 123, class: "OmaSpacesChrome", mapped: true, workspace: { id: 2 }, monitor: 0, size: [800, 600] }

test("the roster preserves decimal IDs and rejects ambiguous windows or invalid metadata", () => {
    const list = [space, { ...space, id: "2", pid: 456, pinned: true }]
    assert.deepEqual(plain(model.roster(JSON.stringify(list))), list)
    for (const delta of [{ id: space.id }, { pid: 123 }, { id: 3 }, { pid: -1 }, { state: "unknown" },
        { revision: "" }, { tabs: null }, { pinned: "true" }]) {
        assert.deepEqual(plain(model.roster(JSON.stringify([space, { ...list[1], ...delta }]))), [])
    }
    assert.equal(model.roster("invalid").length, 0)
    assert.equal(model.roster(JSON.stringify(Array.from({length:9}, (_,i) => ({...space, pid:i+1, id:String(i+1)})))).length, 0)
})

test("a preview needs a mapped window owned by the exact process, even on a hidden workspace", () => {
    assert.equal(model.belongs({ ...win, workspace: { id: -12 }, hidden: true }, space), true)
    for (const delta of [{ pid: 124 }, { mapped: false }, { class: "Google-chrome" }])
        assert.equal(model.belongs({ ...win, ...delta }, space), false)
})

test("Spaces sharing Chrome have distinct previews and anchor the overview to the visible owner", () => {
    const list = [
        { ...space, addresses: ["0x100", "0x101"], state: "agent" },
        { ...space, id: "2", addresses: ["0x200"] },
        { ...space, id: "3", addresses: [] }
    ]
    const entries = model.roster(JSON.stringify(list))
    assert.deepEqual(plain(entries), list)
    const hidden = { ...win, address: "0x101", hidden: true }
    const visible = { ...win, address: "0x200" }
    assert.deepEqual(plain(entries.filter(e => model.belongs(hidden, e))), [list[0]])
    assert.deepEqual(plain(entries.filter(e => model.belongs(visible, e))), [list[1]])
    assert.equal(entries.find(e => model.shown(visible, e, 0, 2))?.id, "2")
    for (const delta of [{ address: "0x300" }, { address: undefined }, { pid: 456 },
        { mapped: false }, { class: "Google-chrome" }])
        assert.equal(entries.some(e => model.belongs({ ...visible, ...delta }, e)), false)
})

test("invalid addresses, duplicate claims and ambiguous legacy PIDs fail closed", () => {
    const owner = { ...space, id: "2", addresses: ["0x1"] }
    for (const addresses of [null, 3, "0x1", [1], [""], ["0x0"], ["0x01"], ["0x10000000000000000"],
        ["0x1,exec"], ["0xff", "0xff"]])
        assert.equal(model.roster(JSON.stringify([{ ...space, addresses }])).length, 0)
    for (const other of [space, { ...space, addresses: ["0x1"] }, { ...space, pid: 456, addresses: ["0x1"] }]) {
        assert.equal(model.roster(JSON.stringify([owner, other])).length, 0)
        assert.equal(model.roster(JSON.stringify([other, owner])).length, 0)
    }
    const mixed = [owner, { ...space, pid: 456 }]
    assert.deepEqual(plain(model.roster(JSON.stringify(mixed))), mixed)
})

test("legacy windows retain the picker without offering a transfer", () => {
    for (const state of model.KINDS)
        assert.equal(model.shown(win, { ...space, state }, 0, 2), ["human", "kept"].includes(state))
    for (const entry of [null, space, { ...space, addresses: [] }])
        assert.equal(model.controlAction(entry), "")
})

test("a visible agent or waiting Space offers only takeover, a manual Space only handback", () => {
    const client = { ...win, address: "0x101" }
    for (const [state, action] of Object.entries({
        agent: "take-visible", waiting: "take-visible", human: "return-visible", kept: ""
    })) {
        const entry = { ...space, state, addresses: [client.address] }
        assert.equal(model.controlAction(entry), action)
        assert.equal(model.shown(client, entry, 0, 2), true)
        for (const delta of [{ hidden: true }, { fullscreen: 2 }, { workspace: {id: 3} }, { monitor: 1 },
            { address: "0x102" }, { size:[300,500] }])
            assert.equal(model.shown({ ...client, ...delta }, entry, 0, 2), false)
    }
})

test("control changes keep the same hit area and leave the tab strip usable to its left", () => {
    for (const [width, buttons] of [[480, 166], [900, 226]]) {
        for (const state of ["human", "agent", "waiting"]) {
            const entry = { ...space, addresses: ["0x100"], state }
            const rect = model.switchBounds({ x: 100, y: 10, width, entry })
            assert.deepEqual(plain(rect), { x: 100 + width - buttons - 6, y: 12, width: buttons, height: 36 })
            const covers = x => model.obscuresSwitch({ at: [x, 20], size: [10, 10] }, rect, {x: 0, y: 0})
            assert.equal(covers(rect.x), true)
            assert.equal(covers(rect.x - 10), false)
        }
    }
})

test("the gear sits left of the counter, and a popup over either button hides the layer", () => {
    const monitor = { x: -1600, y: 120 }
    const rect = model.switchBounds({ x: 100, y: 50, width: 900 })
    assert.deepEqual(plain(rect), { x: 922, y: 52, width: 72, height: 36 })
    const obscures = (x, y) => model.obscuresSwitch({ at: [x, y], size: [10, 10] }, rect, monitor)
    assert.equal(obscures(-665, 178), true)  // gear
    assert.equal(obscures(-630, 178), true)  // counter
    assert.equal(obscures(-688, 178), false) // left of gear
    assert.equal(obscures(-665, 208), false) // below both
})

test("the gear opens settings, independently of the picker and its new Space action", () => {
    const qml = read("Overview.qml")
    assert.match(qml, /id: gear;[^}]*onClicked: root\.openSettings\(\)/)
    assert.match(qml, /function openSettings\(\) \{ Quickshell\.execDetached\(\["omaspaces", "settings"\]\) \}/)
    assert.match(qml, /Quickshell\.execDetached\(\["omaspaces", "panel", "--new"\]\)/)
    assert.equal(JSON.parse(read("i18n/pl.json"))["overview.settings"], "Ustawienia OmaSpaces")
})

test("every catalog carries every string, with the plural forms its language needs", () => {
    const forms = { en: ["one", "other"], da: ["one", "other"], pl: ["one", "few", "many", "other"] }
    const english = JSON.parse(read("i18n/en.json"))
    for (const [language, plural] of Object.entries(forms)) {
        const catalog = JSON.parse(read(`i18n/${language}.json`))
        assert.deepEqual(Object.keys(catalog).sort(), Object.keys(english).sort(), language)
        for (const kind of model.KINDS) {
            assert.deepEqual(Object.keys(catalog["tooltip." + kind]), plural, `${language} ${kind}`)
            for (const form of Object.values(catalog["tooltip." + kind])) assert.match(form, /%1/)
        }
        assert.match(catalog["tooltip.title"], /%1/)
    }
})
