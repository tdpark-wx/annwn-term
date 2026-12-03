#!/usr/bin/env bash
# Runs a command with the locally extracted GTK4/VTE dev libs on the path.
# Usage: ./run.sh cargo build | ./run.sh target/debug/annwn
DEVROOT="$HOME/.local/devroot"
. "$DEVROOT/env.sh"
LIBDIR="$DEVROOT/usr/lib/x86_64-linux-gnu"
export RUSTFLAGS="-L native=$LIBDIR${RUSTFLAGS:+ $RUSTFLAGS}"
export LD_LIBRARY_PATH="$LIBDIR${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
cd "$(dirname "$0")" || exit 1
exec "$@"
