#!/bin/sh
# Step 1 of 3: gets xtool, which signs apps and puts them on an iPhone, and what it needs.
# It goes in a folder of its own; only missing system packages are installed for the whole computer.
set -eu
. "$(dirname "$0")/lib.sh"

step "1 of 3 · Setting up"
missing=
for p in curl python3; do has $p || missing="$missing $p"; done
if [ $system = linux ]; then
    has usbmuxd || [ -x /usr/sbin/usbmuxd ] || [ -S /var/run/usbmuxd ] || missing="$missing usbmuxd"
fi
if [ $system = linux ] || [ $system = wsl ]; then
    [ -e /etc/ssl/certs/ca-certificates.crt ] || [ -e /etc/pki/tls/certs/ca-bundle.crt ] || [ -e /etc/ssl/ca-bundle.pem ] || missing="$missing ca-certificates"
fi
if [ -n "$missing" ]; then
    [ $system != mac ] || stop "Some of Apple's tools are missing:$missing" "Run this, and then this script again: xcode-select --install"
    say "These packages are missing:$missing. Installing them, which may ask for your password."
    as=
    if [ "$(id -u)" != 0 ]; then
        has sudo || stop "There's no sudo here." "Install these yourself:$missing"
        as=sudo
    fi
    ! has pacman || missing=$(echo "$missing" | sed 's/python3/python/')
    # shellcheck disable=SC2086 # They're several words.
    if has apt-get; then $as apt-get update -q && $as apt-get install -qy $missing
    elif has dnf; then $as dnf install -qy $missing
    elif has pacman; then $as pacman -Sy --needed --noconfirm $missing
    elif has zypper; then $as zypper -n install $missing
    else stop "I don't know this Linux's packages." "Install these yourself, and run this again:$missing"; fi
fi
good "The system has what it takes"

if find_xtool && "$xtool" --version > /dev/null 2>&1; then
    good "$("$xtool" --version) is here"
else
    case $system-$(uname -m) in
        mac-*) file=xtool.app.zip sum=19f1a14f029c3df798c9b203779c67cfb87eafe6191ad89fa8d8f2155da28329 ;;
        *-x86_64) file=xtool-x86_64.AppImage sum=1db531d39dcc96e18d7365b990f4803b896b20bbb5c2b4c9aac4da860460f26d ;;
        *-aarch64) file=xtool-aarch64.AppImage sum=81075219339d1dc766dee6f1317bfd2713db6c2ea1642bf6e26943491a0f7616 ;;
        *) stop "xtool isn't made for this kind of processor ($(uname -m))." ;;
    esac
    say "Getting xtool $version from github.com/xtool-org/xtool (about 60 MB)."
    tmp=$(mktemp -d)
    curl -fL --progress-bar "https://github.com/xtool-org/xtool/releases/download/$version/$file" -o "$tmp/$file" ||
        stop "The download didn't work." "Look at your connection, and run this again."
    if has sha256sum; then got=$(sha256sum "$tmp/$file"); else got=$(shasum -a 256 "$tmp/$file"); fi
    [ "${got%% *}" = "$sum" ] || stop "What came isn't the xtool it should be." "Nothing was installed. Run this again."
    mkdir -p "$home"
    rm -rf "$home/xtool-$version" "$home/new"
    mkdir "$home/new"
    if [ $system = mac ]; then
        ditto -xk "$tmp/$file" "$home/new"
    else
        # Unpacked, as WSL and some Linuxes can't open it as it is.
        chmod +x "$tmp/$file"
        (cd "$tmp" && "./$file" --appimage-extract > /dev/null) || stop "xtool can't be unpacked." "Is there room on the disk?"
        rmdir "$home/new"
        mv "$tmp/squashfs-root" "$home/new"
        chmod 755 "$home/new"
    fi
    mv "$home/new" "$home/xtool-$version"
    find_xtool && "$xtool" --version > /dev/null || stop "xtool doesn't start on this system." "Ask for help, with what it said above: https://github.com/youssef1timoumi/Madara/issues"
    good "$("$xtool" --version) is installed in $home"
fi

[ -f "$here/Madara.ipa" ] || say "Madara.ipa isn't beside this script. Get the whole .zip: github.com/youssef1timoumi/Madara/releases"
step "Done. Next: 2-sign-in"
