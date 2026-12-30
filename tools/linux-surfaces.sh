#!/bin/sh
# Exercise the winit X11 and Wayland backends separately under Mesa.
set -eu
cd "$(dirname "$0")/.."
cargo build --locked --example window_probe
probe="${CARGO_TARGET_DIR:-target}/debug/examples/window_probe"
export XDG_RUNTIME_DIR="$(mktemp -d)"
pid=
cleanup() {
    if [ -n "$pid" ]; then kill "$pid" 2>/dev/null || :; wait "$pid" || :; fi
    rm -r "$XDG_RUNTIME_DIR"
}
trap cleanup EXIT
unset WAYLAND_DISPLAY WAYLAND_SOCKET
CANTO_EXPECT_DISPLAY=x11 timeout 35s xvfb-run -a "$probe"
unset DISPLAY
weston --backend=headless-backend.so --socket=canto-ci --idle-time=0 --log="$XDG_RUNTIME_DIR/weston.log" &
pid=$!
export WAYLAND_DISPLAY=canto-ci
for attempt in $(seq 1 100); do
    if [ -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" ]; then break; fi
    sleep 0.1
done
if ! CANTO_EXPECT_DISPLAY=wayland timeout 35s "$probe"; then cat "$XDG_RUNTIME_DIR/weston.log"; exit 1; fi
