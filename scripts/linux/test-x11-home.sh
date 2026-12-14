#!/usr/bin/env bash
# Exercise the real GPUI window with XTest input and independent X11 geometry.
set -euo pipefail
if [ "${1:-}" != "--session" ]; then
    . "$(dirname "$0")/common.sh"
    require cargo xvfb-run dbus-run-session openbox xterm xdotool xwininfo import convert python3 timeout
    cd "$ROOT"
    cargo build --locked -p ansa-desktop
    timeout --kill-after=5s 100s \
        xvfb-run -a -s '-screen 0 1280x800x24 -nolisten tcp' \
        dbus-run-session -- bash "$0" --session "$LOG_DIR" 2>&1 | tee "$LOG_DIR/home.log"
    exit
fi

run_dir=$2
mkdir -p "$run_dir/screens"
unset WAYLAND_DISPLAY WAYLAND_SOCKET
export XDG_SESSION_TYPE=x11
export ANSA_DATA_DIR="$run_dir/profile"
# The Home fixture starts from a settled profile; first-run setup has its own
# capture, so keep the setup card out of the journey.
mkdir -p "$ANSA_DATA_DIR"
printf '{"version":1,"status":"completed","step":"done"}\n' >"$ANSA_DATA_DIR/onboarding.json"
export XDG_CONFIG_HOME="$run_dir/config"
export XDG_CACHE_HOME="$run_dir/cache"
export LIBGL_ALWAYS_SOFTWARE=1
icd=$(find /usr/share/vulkan/icd.d -name 'lvp_icd*.json' -print -quit)
if [ -n "$icd" ]; then export VK_DRIVER_FILES=$icd; fi

openbox --sm-disable >"$run_dir/openbox.log" 2>&1 &
wm=$!
app=
target=
cleanup() {
    if [ -n "$app" ]; then kill "$app" 2>/dev/null || true; fi
    if [ -n "$target" ]; then kill "$target" 2>/dev/null || true; fi
    kill "$wm" 2>/dev/null || true
    wait || true
}
trap cleanup EXIT

await() {
    local description=$1
    shift
    for _ in $(seq 1 100); do
        if "$@"; then return; fi
        sleep 0.1
    done
    echo "Timed out: $description" >&2
    xwininfo -id "${launcher:-0}" >&2 || true
    tail -n 30 "$run_dir/ansa.log" >&2 || true
    return 1
}

find_launcher() {
    launcher=$(xdotool search --onlyvisible --class '^dev\.ansa\.launcher$' 2>/dev/null)
}
active() { [ "$(xdotool getactivewindow 2>/dev/null)" = "$launcher" ]; }
hidden() { xwininfo -id "$launcher" | grep -q 'Map State: IsUnMapped'; }
read_geometry() {
    xwininfo -id "$launcher" | awk '
        /Absolute upper-left X:/ { x=$NF }
        /Absolute upper-left Y:/ { y=$NF }
        /Width:/ { w=$NF }
        /Height:/ { h=$NF }
        END { print x, y, w, h }'
}
height_is() { [ "$(read_geometry | cut -d' ' -f4)" = "$1" ]; }
# Zero-query Home is content-sized between the compact minimum and the
# standard expanded class, so a range assertion is the honest check there.
height_within() {
    local h
    h=$(read_geometry | cut -d' ' -f4)
    [ "$h" -ge "$1" ] && [ "$h" -le "$2" ]
}
# The Action Panel is an overlay: over Home it may only widen the frame as far as
# the overlay needs, never to the standard expanded class.
height_same() { [ "$(read_geometry | cut -d' ' -f4)" = "$1" ]; }
anchored() {
    local actual
    actual=$(read_geometry | cut -d' ' -f1-3)
    if [ "$actual" != "$anchor" ]; then
        echo "Search anchor changed: $anchor -> $actual" >&2
        return 1
    fi
}
shot() {
    active
    # Read the composited root: window capture can return a stale software
    # backing store between transitions.
    xdotool mousemove 5 790
    sleep 0.9
    read -r x y w h <<<"$(read_geometry)"
    import -window root "$run_dir/screens/.root.png"
    convert "$run_dir/screens/.root.png" -crop "${w}x${h}+${x}+${y}" +repage \
        "$run_dir/screens/$1.png"
    rm -f "$run_dir/screens/.root.png"
    printf '%s: %s\n' "$1" "$(read_geometry)"
}
key() { xdotool key --delay 100 "$@"; }
type_text() {
    xdotool keyup ctrl shift alt super space
    xdotool type --delay 40 "$1"
}
search() { xdotool key --repeat 60 BackSpace; type_text "$1"; }
selected_action() { key ctrl+k; sleep 0.25; type_text "$1"; sleep 0.2; key Return; }
setting_has() {
    python3 - "$ANSA_DATA_DIR" "$1" "$2" <<'PY'
import json, pathlib, sqlite3, sys
path, key, expected = sys.argv[1:]
for db in pathlib.Path(path).glob("*.sqlite*"):
    try:
        with sqlite3.connect(f"file:{db}?mode=ro", uri=True, timeout=0.1) as conn:
            row = conn.execute("select value_json from settings where key = ?", (key,)).fetchone()
            if row and expected in json.dumps(json.loads(row[0]), sort_keys=True):
                sys.exit(0)
    except sqlite3.Error:
        pass
sys.exit(1)
PY
}

start() {
    ./target/debug/ansa-desktop --opaque >>"$run_dir/ansa.log" 2>&1 &
    app=$!
    await 'mapped ANSA' find_launcher
    xdotool windowactivate --sync "$launcher"
    await 'ANSA is active' active
    xdotool mousemove --window "$launcher" 200 31 click 1
}
stop() {
    key ctrl+q
    await 'ANSA quit' bash -c '! kill -0 "$1" 2>/dev/null' _ "$app"
    wait "$app"
    app=
}

xterm -class AnsaHomeFocusTarget -T 'ANSA Home Focus Target' -geometry 46x10+15+15 >"$run_dir/target.log" 2>&1 &
target=$!
start
sleep 1
await 'initial home height is content-sized' height_within 240 551
anchor=$(read_geometry | cut -d' ' -f1-3)
shot 02-expanded-home
shot 06-first-use-home

search settings
sleep 2.5
# A pointer event inside the launcher forces the software renderer to present
# the new query frame; clicking the search field does not alter the query.
xdotool mousemove --window "$launcher" 400 31 click 1
sleep 0.8
shot 05-expanded-search
key Return
await 'settings command executed' setting_has launcher_history '"ansa:settings"'
sleep 0.25
shot 10-window-mode-settings
key Return
await 'saved Compact preference' setting_has launcher_preferences '"window_mode": "compact"'
key Escape
await 'compact search-only height' height_is 64
anchored
shot 03-compact-search-only

key ctrl+space
await 'launcher dismissed' hidden
key ctrl+space
await 'launcher summoned' active
await 'compact restored on summon' height_is 64
await 'summon keeps the search anchor' anchored
type_text x
await 'first character reached the focused field and expanded the window' height_is 552
anchored
type_text term
key Escape
await 'clear returns to compact' height_is 64
anchored
key ctrl+k
await 'Action Panel expands into the overlay range' height_within 240 552
anchored
key Escape
await 'closing Action Panel restores compact' height_is 64
anchored
key Down
await 'Down Arrow shows home' height_within 240 552
home_height=$(read_geometry | cut -d' ' -f4)
key ctrl+k
await 'Action Panel fits Home without stretching it' height_same "$home_height"
anchored
key Escape
await 'closing the panel keeps Home' height_same "$home_height"
anchored
key ctrl+shift+h
await 'temporary collapse' height_is 64

search xterm
await 'typed search expanded' height_is 552
selected_action 'add to favorites'
await 'application favorite saved' setting_has launcher_history 'xterm'
search settings
selected_action 'add to favorites'
await 'command favorite saved' setting_has launcher_history 'ansa:settings'
key ctrl+k
sleep 0.35
shot 08-favorite-actions
type_text 'move favorite up'
sleep 0.2
key Return
await 'favorite order persisted' setting_has launcher_history '"ansa:settings",'
key Return
sleep 0.35
key Down Down Return
await 'compact Favorites enabled' setting_has launcher_preferences '"compact_favorites": true'
key Escape
await 'strip has native height' height_is 108
anchored
shot 04-compact-favorites
stop
start
await 'persisted compact strip after restart' height_is 108
anchor=$(read_geometry | cut -d' ' -f1-3)
key Tab Return
await 'first favorite opens its view from strip' height_is 552
anchored
key Escape
await 'return to strip' height_is 108

search 'clipb'
sleep 0.35
key Return
await 'opened Clipboard History' setting_has launcher_history '"clipboard:manage"'
await 'Clipboard History expanded' height_is 552
shot 11-clipboard-from-compact
key Escape
await 'Clipboard History returned to compact' height_is 108
search 'window management'
sleep 0.35
await 'Window Management expanded' height_is 552
shot 12-window-management-from-compact
key Escape
await 'Window Management returned to compact' height_is 108
key Down
await 'home expanded for suggestions' height_within 240 552
shot 07-personalized-home

search scripts
sleep 0.4
type_text 'new Home Fixture :: /bin/sleep 45'
key Return
sleep 0.8
key Escape
search 'Home Fixture'
sleep 0.5
key Return
sleep 0.75
key Escape
await 'left script output for compact home' height_is 108
key Down
await 'opened home while the script still runs' height_within 240 552
shot 09-active-run

stop
echo "PASS: native focus, first character, anchored heights, Favorites, settings and view navigation"
