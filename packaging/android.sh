#!/bin/sh
# Puts the Android download in dist/release. It needs Java 17, Gradle 8.14 and the Android SDK.
#   sh packaging/android.sh
# It's signed with android/signature-<version>.bin, which android/sign.py makes from the same build.
set -eu
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
# Whose key it is: nothing signed with another one gets out.
ours=$(cat android/certificate.sha256)
unsigned=android/app/build/outputs/apk/release/app-release-unsigned.apk
[ "${1:-}" = built ] || (cd android && gradle --no-daemon assembleRelease)
mkdir -p dist/release
apk=dist/release/madara-$version-android.apk
python3 android/sign.py attach "android/signature-$version.bin" "$unsigned" "$apk"
tools=$(find "$ANDROID_HOME/build-tools" -mindepth 1 -maxdepth 1 -name '3*' | sort -V | tail -1)
"$tools/zipalign" -c 4 "$apk"
"$tools/apksigner" verify --verbose --print-certs "$apk" > dist/android.txt || { cat dist/android.txt; rm -f "$apk"; exit 1; }
cat dist/android.txt
grep -q "SHA-256 digest: $ours" dist/android.txt || { echo "It's signed with another key."; rm -f "$apk"; exit 1; }
ls -l "$apk"
