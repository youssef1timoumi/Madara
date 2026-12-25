#!/bin/sh
# Compiles the Linux app inside a bare container (run by linux.sh).
#   AlmaLinux 8: glibc 2.28, so what it makes runs on every distribution since 2018.
#   Alpine: musl.
set -e
if [ -f /etc/alpine-release ]; then
    libc=musl
    apk add -q --no-progress build-base pkgconf cairo-dev pango-dev dbus-dev pulseaudio-dev
    # Linked to the distribution's own libraries, instead of all in one file.
    export RUSTFLAGS="-C target-feature=-crt-static"
else
    libc=glibc
    dnf install -qy gcc pkgconf-pkg-config cairo-devel cairo-gobject-devel pango-devel dbus-devel pulseaudio-libs-devel >/dev/null
    curl -fsSL https://sh.rustup.rs | sh -s -- -qy --profile minimal
    . "$HOME/.cargo/env"
fi
export CARGO_TARGET_DIR=/target/$libc
cargo test --locked
cargo build --locked --release
mkdir -p dist/linux
cp "$CARGO_TARGET_DIR/release/madara" "dist/linux/madara-$libc"
