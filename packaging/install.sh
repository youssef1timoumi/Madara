#!/bin/sh
# Installs the app for you alone, without root:  ./install.sh
# Takes it away again (your settings stay):      ./install.sh remove
set -e
cd "$(dirname "$0")"
bin=$HOME/.local/bin
share=${XDG_DATA_HOME:-$HOME/.local/share}
icon=$share/icons/hicolor/256x256/apps/madara.png
entry=$share/applications/madara.desktop
if [ "$1" = remove ]; then
    rm -f "$bin/madara" "$icon" "$entry" "${XDG_CONFIG_HOME:-$HOME/.config}/autostart/madara.desktop"
    echo "Removed. If it's still running, right-click it and choose Quit."
    exit
fi
missing=$(ldd ./madara 2>&1 | grep -i "=> not found\|error loading" || true)
if [ -n "$missing" ]; then
    echo "Some libraries it needs aren't installed (cairo, pango, dbus and libpulse):"
    echo "$missing"
    exit 1
fi
mkdir -p "$bin" "$(dirname "$icon")" "$(dirname "$entry")"
# A running copy can't be written over, only replaced.
rm -f "$bin/madara"
cp madara "$bin/"
chmod 755 "$bin/madara"
cp madara.png "$icon"
sed "s|^Exec=.*|Exec=\"$bin/madara\"|" madara.desktop > "$entry"
echo "Installed. Open Madara from your apps, or run $bin/madara"
