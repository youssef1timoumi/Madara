#!/bin/sh
# Puts the iPhone download in dist/release: the app, which isn't signed, and the scripts that sign it with
# one's own Apple Account and install it.
#   sh packaging/iphone.sh <the built .ipa>
set -eu
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
name=madara-$version-iphone
# Built on Linux, what's in the share sheet comes out empty.
unzip -p "$1" Payload/Madara.app/PlugIns/MadaraShare.appex/MadaraShare | grep -aq ShareController || {
    echo "The part for the share sheet has nothing in it."
    exit 1
}
rm -rf dist/iphone
mkdir -p "dist/iphone/$name" dist/release
cp ios/install/*.sh ios/install/*.cmd ios/install/*.ps1 ios/install/*.py ios/install/README.txt LICENSE "dist/iphone/$name/"
cp "$1" "dist/iphone/$name/Madara.ipa"
rm -f "dist/release/$name.zip"
(cd dist/iphone && zip -qr "../release/$name.zip" "$name")
ls -l "dist/release/$name.zip"
