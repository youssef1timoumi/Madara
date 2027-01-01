#!/bin/sh
# Builds ios/xtool/Madara.ipa on a Mac that has Xcode, with xtool from its makers. It isn't signed.
#   sh ios/build.sh
set -eu
cd "$(dirname "$0")"
version=1.26.0
sum=19f1a14f029c3df798c9b203779c67cfb87eafe6191ad89fa8d8f2155da28329
tmp=$(mktemp -d)
curl -fsSL "https://github.com/xtool-org/xtool/releases/download/$version/xtool.app.zip" -o "$tmp/xtool.zip"
echo "$sum  $tmp/xtool.zip" | shasum -a 256 -c -
ditto -xk "$tmp/xtool.zip" "$tmp"
xtool=$(find "$tmp/xtool.app" -type f -name xtool -perm +111 | head -1)
"$xtool" --version
"$xtool" dev build -c release --ipa
ls -l xtool/Madara.ipa
