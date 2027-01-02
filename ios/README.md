# Madara for iPhone

Shares screenshots, photos and files with [Madara](../README.md) on your Windows computer, both ways.
It needs iOS 17 or newer.

## Install

It isn't in the App Store. Apple also runs apps that you sign yourself, with your own Apple Account, and a
free one will do. Get `madara-…-iphone.zip` from the [latest release](../../../releases/latest), unpack it, and
run its three scripts one after the other. They check as they go, and say what to do if something's missing.

| | On Windows, open | On Linux or a Mac, in a terminal | It |
| --- | --- | --- | --- |
| 1 | `1-set-up.cmd` | `sh 1-set-up.sh` | gets [xtool](https://xtool.sh), the free program that signs apps, and what it needs |
| 2 | `2-sign-in.cmd` | `sh 2-sign-in.sh` | signs in to Apple, and looks whether your account can sign apps |
| 3 | `3-install.cmd` | `sh 3-install.sh` | puts Madara on the iPhone that's plugged in |

### Signing in may fail right now

Since about 1 January 2027 Apple refuses some sign-ins from xtool, the program the scripts use. It may say
`-20970` or *Your account information was entered incorrectly* although your password is right. Don't try it
over and over, as Apple could lock the account. xtool's makers are [working on it](https://github.com/xtool-org/xtool/issues/582),
and the scripts here will get the fixed version once there is one. If you're signed in already, this may not
affect you.

If you have xtool 1.27 on your computer already, the scripts in 0.4.2 and older stop with `not provisioned
for this server`, and may talk of an agreement with Apple that doesn't exist. Take the
[scripts from here](install) instead, and put them beside the `Madara.ipa` from the .zip.

### What else to know

**Windows needs two things first**, and the scripts tell you if they aren't there: WSL, which is Linux inside
Windows (`wsl --install -d Ubuntu` in a terminal as administrator, then restart), and *Apple Devices* from the
Microsoft Store, for the cable.

**On the iPhone, the first time:** if it says *Untrusted Developer*, go to Settings › General › VPN & Device
Management, tap your account, and *Trust*. If it asks for Developer Mode, turn it on in Settings › Privacy &
Security; the iPhone restarts.

**Every 7 days** a free account's apps stop opening. Plug the iPhone in and run the third script again: the
link stays. Apple allows three such apps on an iPhone at once. With a paid developer account it's a year.

**Your password** goes from xtool to Apple, and the scripts never see it. xtool also asks a public server,
`ani.sidestore.io`, for what makes your computer look like one of Apple's; that gets neither your account nor
your password. It's often busy. The scripts ask it again, and if they give up, try some minutes later. An xtool
you had already may ask another server: 1.27 asks `mac-ani.jkcoxson.com`. You can use another Apple Account
than the one on your iPhone.

## Use

1. On the computer, open Madara's *Phone* page and press *Show code*. Windows asks once whether Madara
   may use the network: allow it on private networks.
2. Scan the code with the iPhone's Camera, or with *Scan the code* in the app. The iPhone asks whether the
   app may find devices on your network: allow it.
3. From then on they find each other whenever the app is open and both are on the same network.

- *Latest screenshot* sends the newest one with one tap. *Send photos* and *Send files* send the rest.
- *Paste*, beside *Send what you copied*, sends a link, text or picture you copied. Links and texts from the
  computer are copied when you tap them.
- In other apps, and right after a screenshot, press Share and pick Madara.
- What you put on the island shows up in the app. Tap it to open it, hold it to save or remove it.

**On different networks** install [Tailscale](https://tailscale.com) on both, sign in with the same account,
and scan the code again. It then has the computer's Tailscale address too.

iOS lets the app listen only while it's open, so there's no notification when the computer shares something.

## Build it yourself

On a Mac with Xcode, `sh ios/build.sh` makes `ios/xtool/Madara.ipa`, as GitHub does for the releases. With
Linux or WSL, [set up xtool](https://xtool.sh) with Swift and Apple's SDK, and then:

    cd ios
    xtool dev                            # builds it and installs it on the iPhone that's plugged in
    xtool dev build -c release --ipa     # only builds xtool/Madara.ipa

`sh install/3-install.sh xtool/Madara.ipa` installs that one. Built on Linux, xtool 1.26 leaves the part for the
share sheet empty: everything else works, and only *Madara* in other apps' share menus does nothing.

## How it's made

| Folder | What |
| --- | --- |
| `LinkCore/` | the link: the code, the encryption, sending and fetching. It builds and tests on Linux |
| `Sources/Madara/` | the app |
| `Sources/MadaraShare/` | what's in the share sheet |
| `install/` | the three scripts |

Every request and answer is sealed with ChaCha20-Poly1305 and the key from the code. An answer belongs to
one request, and a request is done once, however often it's sent. The computer's side is `src/link.rs`.

    cd LinkCore && swift test

To test it with the real other side too, `MADARA_CODE` has to be what the QR code says. `cargo test serves_live
-- --ignored` answers it for a minute, with `MADARA_CODE` as the file to write the code to.
