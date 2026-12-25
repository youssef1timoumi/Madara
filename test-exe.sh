#!/bin/sh
# Builds the tests and copies them to dist/tests.exe (run by build.ps1, inside Docker).
set -e
exe=$(cargo test --locked --no-run --message-format=json | grep -o '"executable":"[^"]*' | cut -d'"' -f4 | tail -1)
cp "$exe" dist/tests.exe
