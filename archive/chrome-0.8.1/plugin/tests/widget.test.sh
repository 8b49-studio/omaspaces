#!/bin/bash
# Loads the real widget in an offscreen Quickshell beside Omarchy's own shell
# sources, with a stand-in `omaspaces` on PATH and a private state folder, and
# checks what it shows as the marker file is touched. Opens no window and never
# talks to the running shell. Pass a folder to keep screenshots of each state.
set -uo pipefail

plugin=$(cd "$(dirname "$0")/.." && pwd) || exit 1
shots=${1:-}
: "${OMARCHY_PATH:=/usr/share/omarchy}"
work=$(mktemp -d)
log=$work/log
qs_pid=""
cleanup() {
  [[ -n $qs_pid ]] && kill "$qs_pid" 2>/dev/null
  rm -rf "$work"
}
trap cleanup EXIT
if [[ -n $shots ]]; then mkdir -p "$shots" && shots=$(cd "$shots" && pwd) || exit 1; fi

mkdir -p "$work/config" "$work/bin" "$work/fake"
for item in "$OMARCHY_PATH"/shell/*; do
  [[ $(basename "$item") == shell.qml ]] || ln -s "$item" "$work/config/$(basename "$item")"
done
echo en > "$work/language"

cat > "$work/bin/omaspaces" <<'EOF'
#!/bin/bash
echo "$*" >> "$FAKE/calls"
[[ $1 == summary ]] || exit 0
[[ -f $FAKE/delay ]] && sleep "$(<"$FAKE/delay")"
mkdir -p -m 700 "$OMASPACES_HOME"
[[ -e $OMASPACES_HOME/desktop.changed ]] || : > "$OMASPACES_HOME/desktop.changed"
[[ -f $FAKE/summary ]] || { echo "no host" >&2; exit 1; }
cat "$FAKE/summary"
EOF
chmod +x "$work/bin/omaspaces"

cat > "$work/config/shell.qml" <<EOF
import QtQuick
import Quickshell
import Quickshell.Io
import qs.Commons
import qs.Ui

ShellRoot {
  id: root
  property var widget: null
  property var button: null
  property string last: ""

  function report() {
    if (!widget || !button) return
    var line = JSON.stringify({
      counts: widget.counts, glyph: button.text.codePointAt(0).toString(16), label: button.labelText,
      active: button.active, dimmed: button.dimmed, visible: widget.visible, tooltip: widget.tooltip,
      width: Math.round(widget.implicitWidth), height: Math.round(widget.implicitHeight)
    })
    if (line === last) return
    last = line
    console.log("STATE " + line)
  }

  PluginBarApi {
    id: api
    pluginId: "omaspaces.browser"
    moduleName: "omaspaces.browser"
    // Fixed colors, so a screenshot reads the same under any theme.
    property bool light: false
    foreground: light ? "#2e3440" : "#c0caf5"
    barForeground: foreground
    background: light ? "#eceff4" : "#16161e"
    urgent: light ? "#bf616a" : "#f7768e"
    fontFamily: Style.font.family
    barSize: vertical ? Style.bar.sizeVertical : Style.bar.sizeHorizontal
    _run: function(command) { console.log("RUN " + command) }
  }

  FloatingWindow {
    implicitWidth: 200
    implicitHeight: 80
    color: api.background
    Rectangle {
      id: frame
      anchors.centerIn: parent
      width: 72
      height: 40
      color: api.background
      Item { id: host; anchors.centerIn: parent; width: 1; height: 1 }
    }
  }

  // The widget's own bindings drive the report; this only prints them.
  Timer { interval: 50; running: true; repeat: true; onTriggered: root.report() }

  Component.onCompleted: {
    var component = Qt.createComponent("file://$plugin/BarWidget.qml")
    if (component.status !== Component.Ready) { console.log("HARNESS_ERROR " + component.errorString()); return }
    widget = component.createObject(host, { bar: api })
    widget.anchors.centerIn = host
    widget.width = Qt.binding(function() { return widget.implicitWidth })
    widget.height = Qt.binding(function() { return widget.implicitHeight })
    for (var i = 0; i < widget.children.length; i++)
      if (widget.children[i].labelText !== undefined) button = widget.children[i]
    console.log("HARNESS_READY")
  }

  IpcHandler {
    target: "harness"
    function click(right: bool): void { root.button.pressed(right ? Qt.RightButton : Qt.LeftButton); console.log("CLICKED") }
    function vertical(on: bool): void { api.vertical = on }
    function hideWhenIdle(on: bool): void { root.widget.settings = { hideWhenIdle: on } }
    function light(on: bool): void { api.light = on }
    function shot(path: string): void {
      frame.grabToImage(function(result) { result.saveToFile(path); console.log("SHOT " + path) }, Qt.size(frame.width * 4, frame.height * 4))
    }
  }
}
EOF

export FAKE=$work/fake OMASPACES_HOME=$work/state OMARCHY_LANGUAGE_FILE=$work/language OMARCHY_PATH
marker=$OMASPACES_HOME/desktop.changed
failures=0

start_shell() {
  PATH=$work/bin:$OMARCHY_PATH/bin:/usr/bin QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software QT_QPA_PLATFORMTHEME= QT_STYLE_OVERRIDE= \
    quickshell -p "$work/config" --no-color >>"$log" 2>&1 </dev/null &
  qs_pid=$!
}
# The real omaspaces, wherever it is installed, stays off the widget's PATH.
ipc() { quickshell ipc -p "$work/config" call harness "$@" >/dev/null; }
calls() { grep -c '^summary$' "$FAKE/calls" 2>/dev/null || true; }
state() { grep -a 'STATE ' "$log" | tail -1 | sed 's/.*STATE //'; }
summary() { printf '{"agent":%d,"waiting":%d,"human":%d,"kept":%d}\n' "$@" > "$FAKE/summary"; }

# wait_for <seconds> <jq filter over the last state> <what it proves>
wait_for() {
  local deadline=$((SECONDS + $1))
  until state | jq -e "$2" >/dev/null 2>&1; do
    if (( SECONDS >= deadline )); then
      echo "FAIL $3"; echo "     last state: $(state)"; failures=$((failures + 1)); return 1
    fi
    sleep 0.1
  done
  echo "ok   $3"
}
check() {
  if eval "$1"; then echo "ok   $2"; else echo "FAIL $2"; failures=$((failures + 1)); fi
}
wait_log() {
  local deadline=$((SECONDS + 5))
  until grep -aq "$1" "$log"; do (( SECONDS >= deadline )) && return 1; sleep 0.1; done
}
shot() {
  [[ -n $shots ]] || return 0
  ipc shot "$shots/$1.png"; wait_log "SHOT $shots/$1.png"
}

# The state folder does not exist yet: the first summary creates it.
summary 0 0 0 0
start_shell
wait_log HARNESS_READY || { echo "FAIL the widget did not load"; cat "$log"; exit 1; }
wait_for 5 '.counts.agent == 0 and .dimmed and (.active | not) and .label == "" and .glyph == "f17f2"' \
  "no Spaces: dimmed outline icon, no count"
check '[[ $(state | jq -r .tooltip) == $'"'"'OmaSpaces (Super + Alt + B)\nNo open Spaces'"'"' ]]' "idle tooltip names the shortcut"
shot idle

summary 1 0 0 1
touch "$marker"
wait_for 5 '.counts.agent == 1 and (.dimmed | not) and (.active | not) and .label == ""' \
  "a touch of the marker made after startup is seen: agent at work, plain icon"
shot agent

# Three touches while a slow summary is in flight: one more read, with the last state.
before=$(calls)
echo 1 > "$FAKE/delay"
summary 1 1 0 0
touch "$marker"
sleep 0.4
summary 1 3 0 0
touch "$marker"; touch "$marker"; touch "$marker"
wait_for 6 '.counts.waiting == 3 and .active and .label == "3" and .glyph == "f17f1"' \
  "changes during a read are read once it ends: urgent filled icon with the count"
rm "$FAKE/delay"
sleep 0.5
check '(( $(calls) - before == 2 ))' "a burst of changes costs two reads, not one each (got $(( $(calls) - before )))"
check '[[ $(state | jq -r .tooltip) == $'"'"'OmaSpaces (Super + Alt + B)\n3 Spaces are waiting for you\nAgent at work in 1 Space'"'"' ]]' \
  "tooltip lists who holds the Spaces, waiting first"
shot waiting
ipc light true
shot waiting-light
ipc light false

echo pl > "$work/language"
wait_for 5 '.tooltip == "OmaSpaces (Super + Alt + B)\n3 przestrzenie czekają na Ciebie\nAgent pracuje w 1 przestrzeni"' \
  "tooltip follows a language switch live, with Polish plurals"
echo en > "$work/language"

ipc vertical true
wait_for 5 '.label == "" and .active' "vertical bar: no count beside the icon, still urgent"
shot waiting-vertical
ipc vertical false

before=$(calls)
ipc click true; ipc click false
wait_log CLICKED
check '[[ $(grep -ac "RUN " "$log") == 1 ]] && grep -aq "RUN omaspaces panel$" "$log"' "left click opens the picker, right click does nothing"
check '(( $(calls) == before ))' "a click reads nothing"

summary 0 0 0 0
touch "$marker"
wait_for 5 '.counts.agent == 0 and .dimmed and .visible' "back to idle: dimmed, still on the bar"
ipc hideWhenIdle true
wait_for 5 '.visible | not' "hideWhenIdle takes it off the bar while idle"
ipc hideWhenIdle false

rm "$FAKE/summary"
touch "$marker"
wait_for 5 '.counts == null and .dimmed and (.tooltip | endswith("Status unavailable"))' \
  "a failed summary shows no status rather than zero"
shot unavailable

# A summary that hangs is stopped, and the change that came meanwhile is read.
echo 60 > "$FAKE/delay"
touch "$marker"
sleep 0.5
rm "$FAKE/delay"
summary 0 1 0 0
touch "$marker"
wait_for 15 '.counts.waiting == 1 and .label == "1"' "a hung summary is stopped after 10 s and the next one read"

kill "$qs_pid"; wait "$qs_pid" 2>/dev/null
check '! grep -aE "BarWidget.qml|Model.js" "$log" | grep -aqiE "warn|error"' "the widget logged no QML warnings"

# With the state folder in place, startup is one read.
: > "$log"
before=$(calls)
start_shell
wait_log HARNESS_READY
wait_for 5 '.counts.waiting == 1' "a restart shows the current state"
sleep 0.5
check '(( $(calls) - before == 1 ))' "startup reads the summary once (got $(( $(calls) - before )))"
kill "$qs_pid"; wait "$qs_pid" 2>/dev/null

# Without the command the widget stays quiet, and wakes once it is installed.
: > "$log"
mv "$work/bin/omaspaces" "$work/fake/omaspaces"
start_shell
wait_log HARNESS_READY
wait_for 5 '.counts == null and .dimmed' "no omaspaces command: dimmed, no status"
mv "$work/fake/omaspaces" "$work/bin/omaspaces"
touch "$marker"
wait_for 5 '.counts.waiting == 1' "the command appearing later is picked up on the next change"

if (( failures )); then
  echo "--- log"; grep -av 'STATE ' "$log" | tail -30
  exit 1
fi
echo "all passed"
