# What the three scripts share. Not to be run by itself.
version=1.26.0
home=${XDG_DATA_HOME:-$HOME/.local/share}/madara-iphone
here=$(cd "$(dirname "$0")" && pwd)
helpers=

if [ -t 1 ]; then b=$(printf '\033[1m'); g=$(printf '\033[32m'); r=$(printf '\033[31m'); n=$(printf '\033[0m'); else b= g= r= n=; fi
say() { printf '%s\n' "$*"; }
step() { printf '\n%s%s%s\n' "$b" "$*" "$n"; }
good() { printf '%s✓%s %s\n' "$g" "$n" "$*"; }
stop() {
    printf '\n%s✗ %s%s\n' "$r" "$1" "$n" >&2
    shift
    for line in "$@"; do printf '  %s\n' "$line" >&2; done
    exit 1
}
has() { command -v "$1" > /dev/null 2>&1; }

case $(uname -s) in
    Darwin) system=mac ;;
    Linux) if grep -qi microsoft /proc/version 2> /dev/null; then system=wsl; else system=linux; fi ;;
    *) stop "This works on Linux, on a Mac, and on Windows with WSL." "On Windows, open the .cmd file with the same name." ;;
esac

# The xtool that 1-set-up.sh put here, or one that was there already.
find_xtool() {
    for x in "$home/xtool-$version/usr/bin/xtool" "$home/xtool-$version/xtool.app/Contents/Resources/bin/xtool" "$(command -v xtool || true)"; do
        if [ -n "$x" ] && [ -x "$x" ]; then xtool=$x; return 0; fi
    done
    return 1
}
need_xtool() {
    find_xtool || stop "xtool isn't here yet." "Run 1-set-up first."
    has python3 || stop "Python 3 isn't here yet." "Run 1-set-up first."
}

tidy() {
    for p in $helpers; do kill "$p" 2> /dev/null || true; done
    [ -z "${tmp:-}" ] || rm -rf "$tmp"
}
trap tidy EXIT
trap 'exit 130' INT TERM

# Starts a part of helper.py, and waits until it says which port it has.
helper() {
    : > "$tmp/$1"
    python3 -I "$here/helper.py" "$1" > "$tmp/$1" 2> "$tmp/$1.log" &
    helpers="$helpers $!"
    for _ in 1 2 3 4 5 6 7 8 9 10; do
        port=$(head -1 "$tmp/$1")
        [ -z "$port" ] || return 0
        sleep 0.5
    done
    stop "A helper didn't start." "$(tail -1 "$tmp/$1.log")"
}

# The server xtool 1.26 asks for a part of Apple's sign-in is often busy. This asks it again. Other versions
# ask another server, and a sign-in from one doesn't work with the other: those are left alone.
patient() {
    tmp=${tmp:-$(mktemp -d)}
    case $("$xtool" --version 2> /dev/null) in *1.26.*) ;; *) return 0 ;; esac
    helper sign-in
    XTL_OMNISETTE_URL=http://127.0.0.1:$port
    export XTL_OMNISETTE_URL
}

# On Windows the cable is Windows' own: WSL gets to the iPhone through Apple's driver there.
reach_phone() {
    tmp=${tmp:-$(mktemp -d)}
    [ $system = wsl ] && [ -z "${USBMUXD_SOCKET_ADDRESS:-}" ] || return 0
    helper usb
    USBMUXD_SOCKET_ADDRESS=127.0.0.1:$port
    export USBMUXD_SOCKET_ADDRESS
}

# Runs xtool, shows what it says, and keeps it in $tmp/said.
run_xtool() {
    { code=0; "$xtool" "$@" 2>&1 || code=$?; echo "$code" > "$tmp/code"; } | tee "$tmp/said"
    return "$(cat "$tmp/code")"
}
said() { grep -qiE "$1" "$tmp/said"; }

explain() {
    if said 'server busy|HTTP 50[0-9]|HTTP 429'; then
        stop "The sign-in server is too busy right now." "Nothing is broken. Try again in some minutes."
    elif said 'not logged in|unauthorized|session.*expired|log ?in again|HTTP 401'; then
        stop "Apple wants you to sign in again." "Run 2-sign-in, and then this again."
    elif said 'not provisioned|-45061'; then
        stop "The sign-in server doesn't know this computer any more." "Run this, then 2-sign-in, and then this again:" "$xtool auth logout --reset-2fa"
    elif said 'agreement|PLA Update'; then
        stop "Apple has an agreement for you to read first." "Sign in at https://developer.apple.com/account and look for it there."
    elif said 'network|could not resolve|timed out|offline'; then
        stop "The internet can't be reached." "Look at your connection, and try again."
    fi
}
