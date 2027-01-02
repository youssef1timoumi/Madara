<div align="center">

<img src="assets/icon.png" width="96" alt="">

# Madara

**A live island for the edge of your screen, on Windows and Linux.**<br>
Lyrics that light up as they're sung, your music, notifications, files to and from your phone, a calendar, and a face with a life of its own, in one small, light app written in Rust.

[Download](../../releases/latest) · [Install](#install) · [Build](#build)

<img src="docs/lyrics.gif" width="840" alt="Lyrics light up word by word in the notch. Pointed at, it opens into the player.">

</div>

- **Light.** No web view, no UI framework, no GPU device. It draws itself only when something changes, and takes about 25 MB of memory on Windows with lyrics moving.
- **One small file on Windows.** About 1 MB, nothing to install.
- **Private.** No account, no tracking. [What it sends](#what-it-sends) is one short list.

## What it does

### Music and lyrics

At rest it's a notch with the song's cover, and bars that move with the sound. Point at it for the
player: seek, previous, play, next and volume, for any app that tells the system what it's playing
(on Linux, any MPRIS player). It stays with the first player for as long as that plays.

Press the CC button and each word lights up as it's sung, in the panel (press a line to go there)
and beside the cover. Slowed and sped-up edits get their lyrics stretched to fit, and for a song
that's off, − and + under them make them come earlier or later.

With nothing playing it has a face: awake while you use the computer, asleep once you haven't touched the mouse
or a key for 30 seconds. Every hour it says hi, unless you turn that off in the settings.

<img src="docs/hello.gif" width="840" alt="The face sleeps, wakes up as the mouse moves, waves, blinks, and makes way for a song and its lyrics.">

Now and then it does something by itself, as long as nothing plays and no app uses the microphone or a
camera. Carry it to another edge and it gets dizzy, too. *Eyes play* in the settings makes that more or less
often, or never, and *Show next* shows them one by one.

<img src="docs/eyes.gif" width="840" alt="The eight things the face does: it says a word, follows your pointer, winks, gets suspicious, yawns, juggles its eyes, falls in love and gets dizzy.">

### Your phone

Put a file or a screenshot on the island and it's on your Android phone or iPhone. Send one from the
phone, and the island shows it coming. Link them once: press *Show code* on the Phone page and scan it with
the app. So far the computer has to be one with Windows.

- **To the phone:** drag files onto the island, or press *Paste* or *Screenshot* on the page.
- **To the computer:** in the app your latest screenshot is one tap away, and *Madara* is in the
  share menu of every other app. Files land in `Downloads\Madara`.
- **What you copied:** links, text and pictures go both ways. Paste them on one side, and one press copies them
  on the other.
- **Nobody in between:** they go straight from one to the other over your Wi-Fi, sealed with a key that's
  only in the code. On different networks it works with [Tailscale](https://tailscale.com) on both.

**The app for Android** (10 or newer) is the file that ends in `android.apk` in the [latest release](../../releases/latest): open it on
the phone, and allow your browser to install it. [More about it](android/README.md).

**The app for iPhone** (iOS 17 or newer) isn't in the App Store, so you sign it with your own Apple Account,
a free one will do. The file that ends in `iphone.zip` in the [latest release](../../releases/latest) has three scripts that do
it: one sets up what's needed, one signs in, and one installs it. [Step by step](ios/README.md).
In January 2027 Apple began to refuse some of these sign-ins: [what to know first](ios/README.md#signing-in-may-fail-right-now).

Nothing listens on your network until you press *Show code*. Then Windows asks once whether Madara may:
allow it on private networks.

<img src="docs/phone.png" width="840" alt="The Phone page with its code, and with a link, a photo and a text shared both ways.">

### Quick controls

A row under the player: Wi-Fi, the Bluetooth settings, the hotspot (Windows only), flight mode, and the
brightness of a built-in screen. On the other pages Wi-Fi is beside the date. What your computer
doesn't have isn't shown, and *Quick controls* in the settings hides all of it.

<img src="docs/controls.gif" width="840" alt="Turning Wi-Fi and flight mode off and on, then dragging the brightness.">

### Notifications

Each drops out of the island as a card in its app's colors. What you haven't seen yet from the same app
lies under it, and spreads out when you point at it. Press a card to open the app, the × to remove it, or
the arrow to put it away and keep it in the list.
The last 50 have a page of their own, in a pile for each app that unfolds when you point at it. *Clear all*
empties it.

<img src="docs/notifications.png" width="840" alt="Left, a card with what the same app sent before spread out under it. Right, the page with a pile for each app and the button Clear all.">

While words are sung, only the app's icon swings beside them, and opening the island shows what you missed.

On Windows, turn on *Hide Windows' own pop-ups* in the settings to see each notification once, here.
The sounds still play, and everything stays in the notification center. An app's very first notification
still pops up, and so do alarms and phone calls, which need their buttons. Quitting Madara brings the
pop-ups back; if it was ended from the Task Manager, open it and quit it once.

<img src="docs/bell.gif" width="840" alt="The app's icon swings beside the lyrics.">

### Microphone and camera

A yellow dot shows while an app uses the microphone, a red one while an app uses a camera, and a pop-up
says which app it is as it starts. Open the island to mute the microphone for every app at once; the dot
is hollow while it's muted. It shows what the system reports, so it helps you notice an app that listens
when it shouldn't, but it isn't an antivirus: malware deep in the system can hide from it.

<img src="docs/watch.gif" width="840" alt="A pop-up names the app that uses the microphone, then the camera. Opened, the island lists both, with a Mute button.">

### Sound

Every output has a line, with the apps that play on it. Drag an app to another line and it plays there:
music on the speakers and a call on the headphones, for example. Press an app to change its volume, or an
output to pick its icon. Both are remembered. Some apps only move once you pause them and play again, and
an app that has an output chosen in its own settings keeps to it. A browser moves as a whole, not tab by tab.

<img src="docs/sound.gif" width="840" alt="Dragging a voice chat to the headphones and music to the TV, then turning a game down.">

### Calendar

Press a day to mark it and say why. On that day it reminds you.

<img src="docs/calendar.gif" width="840" alt="Marking 31 December with a reason.">

### Anywhere you like

Hold it and drag it along any edge, or to another screen. One press in the settings centers it on the
top, bottom, left or right. It can also float, or show the time, and it
gets out of the way while an app is full screen.

<img src="docs/drag.gif" width="840" alt="Dragging the island from the top edge to the right one.">

Scroll on it to change the volume, or while it's open to change pages (over a long list, to go through that). The settings are behind the
gear, or a right-click:

<img src="docs/settings.png" width="840" alt="The settings window.">

*The moving ones were recorded live on Linux, but for the face's eight. The song, the apps, the message and the switches are made up for the demo.*

## Install

Get it from the [latest release](../../releases/latest). `x86_64` is for Intel and AMD processors, `aarch64` for ARM.

**Windows 10 and 11:** download the `.exe` and open it. That's the whole app, there's nothing to
install. It isn't signed, so Windows may say it doesn't know it: *More info*, then *Run anyway*.
Turn on *Start with Windows* in its settings to have it always there.

**Linux:**

| Distribution | Download | Install |
| --- | --- | --- |
| Debian 11+, Ubuntu 20.04+, Mint, Pop!_OS | `.deb` | `sudo apt install ./madara-*.deb` |
| Fedora | `.rpm` | `sudo dnf install ./madara-*.rpm` |
| openSUSE | `.rpm` | `sudo zypper install --allow-unsigned-rpm ./madara-*.rpm` |
| Arch, Manjaro, EndeavourOS | `.pkg.tar.zst` | `sudo pacman -U ./madara-*.pkg.tar.zst` |
| Alpine, postmarketOS | `.apk` | `sudo apk add --allow-untrusted ./madara-*.apk` |
| Others with glibc 2.28 or newer | `linux-glibc.tar.gz` | unpack it, then `./install.sh` (no root needed) |
| Others with musl, like Void musl | `linux-musl.tar.gz` | the same |

NixOS doesn't run programs built for other distributions: build it from source there.

### On Linux

- It's an X11 app. On Wayland it goes through XWayland, which nearly every desktop has. There, some
  desktops may not let it have the keyboard to type why a day is marked, and it can't tell that a
  native Wayland app is full screen or whether you're at the computer, so its face stays asleep.
- Without a compositor it still works, with harder corners and no shadow.
- Volume and the moving bars need PulseAudio, or PipeWire with `pipewire-pulse`.
- There's no tray icon. Right-click the island for the settings and to quit; opening the app again opens it too.

## What it sends

While the lyrics button is on, a song's title, artist and length go to [LRCLIB](https://lrclib.net) and
[Unison](https://unison.betterlyrics.org), to find its lyrics. It's off until you press it. On Linux, a
cover that a player only gives a link to is fetched from that link. Files you share with your phone go
to it directly, encrypted, and nowhere else. That's all. Notifications are kept in
memory only, and your settings and marked days stay in files on your computer.

## Build

**The Linux downloads**, all in `dist/release`, with nothing but Docker:

    sh packaging/linux.sh

Or only the app, with Rust and the development packages of cairo, pango, dbus and libpulse
(`libcairo2-dev libpango1.0-dev libdbus-1-dev libpulse-dev` on Debian):

    cargo build --release

**Windows**, with Rust and Microsoft's C++ build tools: `cargo build --release`. The downloads are made this
way. Or without them, with Docker running, in PowerShell:

    .\build.ps1             # dist\madara.exe (quit the app first)
    .\build.ps1 -Test       # clippy and tests too
    .\build.ps1 -Snapshot   # every view drawn into .\snapshots, to check the design

That uses an image called `ytm-build`, which needs Rust with the `x86_64-pc-windows-gnu` target and MinGW.
With Debian 12's MinGW and the Rust of January 2027, the `.exe` crashes as it starts.

**A release:** set the version in `Cargo.toml`, describe it in `CHANGELOG.md`, and push a tag like
`v0.1.0`. GitHub builds every download and publishes the release. Pushed to the branch `try-release`, it does
all but publish. The Android app needs its
signature first: [how](android/README.md#a-release).

## Where things are

| File | What |
| --- | --- |
| `src/app.rs` | the app: timers, the pointer, what opens and closes |
| `src/island.rs` | the views, their layout, animation and clicks |
| `src/prefs.rs` | the settings window |
| `src/controls.rs` | Wi-Fi, Bluetooth, the hotspot, flight mode and brightness |
| `src/face.rs` | the face that sleeps and says hi |
| `src/tricks.rs` | what the face does by itself |
| `src/toast_page.rs` | the card for a notification, and lists that scroll |
| `src/link.rs`, `src/phone_page.rs` | the link with the phone, and its page |
| `android/` | the Android app |
| `ios/` | the iPhone app, and the scripts that install it |
| `src/settings.rs` | what's set, and its file |
| `src/lyrics.rs` | finds a song's lyrics |
| `src/marks.rs` | marked days, and the field to type in |
| `src/media.rs`, `toasts.rs`, `audio.rs`, `art.rs`, `draw.rs`, `when.rs` | what both systems share about songs, notifications, sound, covers, drawing and time |
| `src/windows/` | Windows' side of those: Direct2D in software, media sessions, notifications, WASAPI |
| `src/linux/` | Linux's side: X11, cairo and pango, MPRIS, D-Bus, PulseAudio |
| `packaging/` | the downloads |

## License

[GPL-3.0](LICENSE). The way lyrics are matched comes from Reiner's Music, a fork of
[ytm-rs](https://github.com/grapedjuice/ytm-rs) by GrapeJuice and its contributors. The libraries it's
built with are in [THIRD-PARTY.txt](THIRD-PARTY.txt).
