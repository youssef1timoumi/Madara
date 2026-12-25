#!/bin/sh
# Makes every Linux download in dist/release, for the kind of processor it runs on. Needs only Docker.
#   sh packaging/linux.sh           all of it
#   sh packaging/linux.sh package   only the packages, from what's compiled in dist/linux
set -e
cd "$(dirname "$0")/.."
# Git Bash on Windows would rewrite the paths inside the containers.
export MSYS_NO_PATHCONV=1
here=$(pwd -W 2>/dev/null || pwd)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
case $(docker version -f '{{.Server.Arch}}') in
    arm64) arch=arm64 machine=aarch64 ;;
    *) arch=amd64 machine=x86_64 ;;
esac

# Made here and not by Docker, whose folders would be root's.
mkdir -p dist/linux dist/release

compile() {
    docker run --rm -v "$here:/app" -v "madara-$1:/target" -w /app "$2" sh packaging/compile.sh
}
if [ "$1" != package ]; then
    compile glibc almalinux:8 & glibc=$!
    compile musl rust:1-alpine & musl=$!
    wait $glibc
    wait $musl
fi

pack() {
    docker run --rm -v "$here:/app" -w /app -e VERSION="$version" -e ARCH="$arch" -e BINARY="$2" \
        goreleaser/nfpm package -f packaging/nfpm.yaml -p "$1" -t "dist/release/madara-$version-$machine.$3"
}
pack deb dist/linux/madara-glibc deb
pack rpm dist/linux/madara-glibc rpm
pack archlinux dist/linux/madara-glibc pkg.tar.zst
pack apk dist/linux/madara-musl apk

# For everything else: unpack it, and run install.sh or the app itself.
for libc in glibc musl; do
    name=madara-$version-$machine-linux-$libc
    rm -rf "dist/linux/$name"
    mkdir -p "dist/linux/$name"
    cp "dist/linux/madara-$libc" "dist/linux/$name/madara"
    cp assets/icon.png "dist/linux/$name/madara.png"
    cp packaging/madara.desktop packaging/install.sh LICENSE THIRD-PARTY.txt "dist/linux/$name/"
    # With their modes spelled out: Windows, where this may run, doesn't keep them.
    tar="tar -C dist/linux --owner=0 --group=0"
    $tar --mode=755 -cf "dist/linux/$name.tar" "$name/madara" "$name/install.sh"
    $tar --mode=644 -rf "dist/linux/$name.tar" "$name/madara.desktop" "$name/madara.png" "$name/LICENSE" "$name/THIRD-PARTY.txt"
    gzip -9c "dist/linux/$name.tar" > "dist/release/$name.tar.gz"
    rm "dist/linux/$name.tar"
done
ls -l dist/release
