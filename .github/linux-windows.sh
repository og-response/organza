#!/bin/sh
# Runs the tests that need a window: those of X11 on a server without a screen,
# those of Wayland in Sway without one, what a screen reader finds in a window,
# and a click on a notification of one.
set -eu
if [ "${1-}" = each ]; then
    # Each test has a process of its own: one that crashes does not hide the others.
    answer=0
    for name in $(cargo test -q -p organza-linux --lib --locked -- --ignored --list "$2" | sed -n 's/: test$//p'); do
        cargo test -q -p organza-linux --lib --locked -- --ignored --exact --nocapture "$name" || {
            answer=$?
            echo "FAILED: $name"
        }
    done
    exit "$answer"
fi
cargo test -p organza-linux --lib --locked --no-run
cargo build -p organza-desktop --example window --example notify --locked
# The pointers that the tests look at.
export XCURSOR_THEME=DMZ-White
answer=0
echo '::group::X11'
xvfb-run -a -s '-screen 0 1280x800x24' sh "$0" each x11::tests || answer=$?
echo '::endgroup::'
echo '::group::A screen reader'
xvfb-run -a -s '-screen 0 1280x800x24' \
    dbus-run-session -- python3 .github/screen-reader.py target/debug/examples/window || answer=$?
echo '::endgroup::'
echo '::group::Notifications'
xvfb-run -a -s '-screen 0 1280x800x24' \
    dbus-run-session -- python3 .github/notifications.py target/debug/examples/notify || answer=$?
echo '::endgroup::'
echo '::group::Wayland'
XDG_RUNTIME_DIR=$(mktemp -d)
chmod 700 "$XDG_RUNTIME_DIR"
export XDG_RUNTIME_DIR
log="$XDG_RUNTIME_DIR/sway.log"
cat > "$XDG_RUNTIME_DIR/config" <<'END'
output HEADLESS-1 resolution 1280x800
output * background #808080 solid_color
default_border none
default_floating_border none
focus_follows_mouse no
for_window [app_id=".*"] floating enable
END
WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman \
    sway -d -c "$XDG_RUNTIME_DIR/config" > "$log" 2>&1 &
sway=$!
for _ in $(seq 100); do
    SWAYSOCK=$(find "$XDG_RUNTIME_DIR" -name 'sway-ipc.*' | head -n 1)
    WAYLAND_DISPLAY=$(find "$XDG_RUNTIME_DIR" -name 'wayland-?' -exec basename {} \;)
    export SWAYSOCK WAYLAND_DISPLAY
    if [ -n "$SWAYSOCK" ] && [ -n "$WAYLAND_DISPLAY" ] && swaymsg -t get_outputs > /dev/null 2>&1; then
        break
    fi
    sleep 0.1
done
swaymsg -t get_outputs
sh "$0" each wayland::tests || answer=$?
kill "$sway" || true
echo '::endgroup::'
if [ "$answer" != 0 ]; then
    grep -v 'DEBUG' "$log" | tail -n 60
fi
exit "$answer"
