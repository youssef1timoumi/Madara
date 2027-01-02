#!/bin/sh
# Step 2 of 3: signs in to Apple, and looks whether everything's right with the account.
#   sh 2-sign-in.sh --again    signs in with another account
set -eu
. "$(dirname "$0")/lib.sh"
need_xtool
patient

step "2 of 3 · Signing in to Apple"
if [ "${1:-}" != --again ] && "$xtool" auth status > "$tmp/said" 2>&1 && said '^Logged in'; then
    good "You're signed in already$(sed -n 's/^- Apple ID: */ as /p' "$tmp/said")"
    say "  (For another account: sh 2-sign-in.sh --again)"
else
    say "Apple only lets an app on your iPhone that somebody signed: with a free Apple Account, that's you."
    say "xtool asks for your account and password now, and for the code that Apple sends you. They go to"
    say "Apple, and this script never sees them. Use another Apple Account if you'd rather."
    say ""
    [ -t 0 ] || stop "This has to ask you something." "Run it in a terminal."
    # Not through run_xtool: what's typed here is nobody's business.
    "$xtool" auth login --mode password || stop "Signing in didn't work." \
        "· If it said -20970, it may not be your password: Apple refuses some versions of xtool. Don't try it" \
        "  over and over, and look here: https://github.com/xtool-org/xtool/issues/582" \
        "· Is the password right? You can try it at https://account.apple.com" \
        "· The account needs two-factor authentication, and a code comes to your iPhone." \
        "· If it said \"busy\" or 503, its server has too much to do: try again in some minutes."
fi

say "Looking whether Apple lets this account sign apps…"
if "$xtool" ds teams list > "$tmp/said" 2>&1 < /dev/null && [ -s "$tmp/said" ]; then
    good "It does"
else
    explain
    tail -5 "$tmp/said" | cut -c1-400
    stop "Apple doesn't let this account sign apps yet." \
        "Sign in once at https://developer.apple.com/account and accept what it asks. It's free." "Then run this again."
fi
step "Done. Next: plug in your iPhone, unlock it, and run 3-install"
