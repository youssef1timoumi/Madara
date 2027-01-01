# Madara for iPhone

Shares screenshots, photos and files with [Madara](../README.md) on your Windows computer, both ways.
It needs iOS 17 or newer.

## Use

1. On the computer, open Madara's *iPhone* page and press *Show code*. Windows asks once whether Madara
   may use the network: allow it on private networks.
2. Scan the code with the iPhone's Camera, or with *Scan the code* in the app. The iPhone asks whether the
   app may find devices on your network: allow it.
3. From then on they find each other whenever the app is open and both are on the same network.

- *Latest screenshot* sends the newest one with one tap. *Send photos* and *Send files* send the rest.
- In other apps, and right after a screenshot, press Share and pick Madara.
- What you put on the island shows up in the app. Tap it to open it, hold it to save or remove it.

**On different networks** install [Tailscale](https://tailscale.com) on both, sign in with the same account,
and scan the code again. It then has the computer's Tailscale address too.

iOS lets the app listen only while it's open, so there's no notification when the computer shares something.

## Build and install

It isn't in the App Store. With Linux, or WSL on Windows, and [xtool](https://xtool.sh) set up:

    cd ios
    xtool dev                            # builds it and installs it on the iPhone that's plugged in
    xtool dev build -c release --ipa     # only builds xtool/Madara.ipa

With a free Apple account it works for 7 days, and then it's installed again the same way: the link stays.
Apple allows three such apps on an iPhone at once.

From WSL with mirrored networking, the iPhone is reached through Apple's driver on Windows (it comes with
*Apple Devices* or iTunes, which has to run):

    USBMUXD_SOCKET_ADDRESS=127.0.0.1:27015 xtool install --usb Madara.ipa

## How it's made

| Folder | What |
| --- | --- |
| `LinkCore/` | the link: the code, the encryption, sending and fetching. It builds and tests on Linux |
| `Sources/Madara/` | the app |
| `Sources/MadaraShare/` | what's in the share sheet |

Every request and answer is sealed with ChaCha20-Poly1305 and the key from the code. An answer belongs to
one request, and a request is done once, however often it's sent. The computer's side is `src/link.rs`.

    cd LinkCore && swift test

To test it with the real other side too, `MADARA_CODE` has to be what the QR code says. `cargo test serves_live
-- --ignored` answers it for a minute, with `MADARA_CODE` as the file to write the code to.
