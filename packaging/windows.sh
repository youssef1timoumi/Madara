#!/bin/sh
# Puts the Windows downloads in dist/release: the .exe itself, and a .zip with the licenses.
#   sh packaging/windows.sh <the built .exe>
set -e
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
name=madara-$version-x86_64-windows
rm -rf "dist/windows"
mkdir -p "dist/windows/$name" dist/release
cp "$1" "dist/windows/$name/madara.exe"
cp LICENSE THIRD-PARTY.txt "dist/windows/$name/"
cp "$1" "dist/release/$name.exe"
rm -f "dist/release/$name.zip"
cd dist/windows
zip -qr "../release/$name.zip" "$name"
