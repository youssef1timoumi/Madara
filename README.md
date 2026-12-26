<div align="center">

<img src="assets/icon.png" width="96" alt="">

# Madara

**A live island for the edge of your screen, on Windows and Linux.**<br>
Lyrics that light up as they're sung, your music, notifications, a calendar, and which app plays on which speaker, in one small, light app written in Rust.

[Download](../../releases/latest) · [Install](#install) · [Build](#build)

<img src="docs/lyrics.gif" width="840" alt="Lyrics light up word by word in the notch. Pointed at, it opens into the player.">

</div>

- **Light.** No web view, no UI framework, no GPU device. It draws itself only when something changes, and takes about 25 MB of memory on Windows with lyrics moving.
- **One small file on Windows.** Under 1 MB, nothing to install.
- **Private.** No account, no tracking. [What it sends](#what-it-sends) is one short list.

## What it does

### Music and lyrics

At rest it's a notch with the song's cover, and bars that move with the sound. Point at it for the
player: seek, previous, play, next and volume, for any app that tells the system what it's playing
(on Linux, any MPRIS player). It stays with the first player for as long as that plays.

Press the CC button and each word lights up as it's sung, in the panel (press a line to go there)
and beside the cover. Slowed and sped-up edits get their lyrics stretched to fit, and the settings can
shift them for a song that's off.

### Notifications

They pop up as they arrive (click to open the app), and the latest three have a page of their own.
While words are sung, only the app's icon swings beside them, and opening the island shows what you missed.

On Windows, turn on *Hide Windows' own pop-ups* in the settings to see each notification once, here.
The sounds still play, and everything stays in the notification center. An app's very first notification
still pops up, and so do alarms and phone calls, which need their buttons. Quitting Madara brings the
pop-ups back; if it was ended from the Task Manager, open it and quit it once.

<img src="docs/bell.gif" width="840" alt="The app's icon swings beside the lyrics. Opening the island shows the notification.">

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

Scroll on it to change the volume, or while it's open to change pages. The settings are behind the
gear, or a right-click:

<img src="docs/settings.png" width="840" alt="The settings window.">

*Recorded live on Linux. The song, the apps and the message are made up for the demo.*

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
  native Wayland app is full screen.
- Without a compositor it still works, with harder corners and no shadow.
- Volume and the moving bars need PulseAudio, or PipeWire with `pipewire-pulse`.
- There's no tray icon. Right-click the island for the settings and to quit; opening the app again opens it too.

## What it sends

While the lyrics button is on, a song's title, artist and length go to [LRCLIB](https://lrclib.net) and
[Unison](https://unison.betterlyrics.org), to find its lyrics. It's off until you press it. On Linux, a
cover that a player only gives a link to is fetched from that link. That's all. Notifications are kept in
memory only, and your settings and marked days stay in files on your computer.

## Build

**The Linux downloads**, all in `dist/release`, with nothing but Docker:

    sh packaging/linux.sh

Or only the app, with Rust and the development packages of cairo, pango, dbus and libpulse
(`libcairo2-dev libpango1.0-dev libdbus-1-dev libpulse-dev` on Debian):

    cargo build --release

**Windows**, with Rust: `cargo build --release`. Or without it, with Docker running, in PowerShell:

    .\build.ps1             # dist\madara.exe (quit the app first)
    .\build.ps1 -Test       # clippy and tests too
    .\build.ps1 -Snapshot   # every view drawn into .\snapshots, to check the design

That uses an image called `ytm-build`, which needs Rust with the `x86_64-pc-windows-gnu` target and MinGW.

**A release:** set the version in `Cargo.toml`, describe it in `CHANGELOG.md`, and push a tag like
`v0.1.0`. GitHub builds every download and publishes the release.

## Where things are

| File | What |
| --- | --- |
| `src/app.rs` | the app: timers, the pointer, what opens and closes |
| `src/island.rs` | the views, their layout, animation and clicks |
| `src/prefs.rs` | the settings window |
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
