# Madara for Android

Shares screenshots, photos and files with [Madara](../README.md) on your Windows computer, both ways.
It needs Android 10 or newer, and is very small.

<img src="../docs/android.png" width="840" alt="The app before it's linked, with files shared both ways, and in another app's share menu.">

## Install

Open `madara-…-android.apk` from the [latest release](../../../releases/latest) on the phone. Android asks once
whether your browser may install apps: allow it. It may also say that it doesn't know who made the app, as it's
not from the Play Store. For a new version, do the same again. The link stays.

## Use

1. On the computer, open Madara's *Phone* page and press *Show code*. Windows asks once whether Madara
   may use the network: allow it on private networks.
2. In the app, press *Scan the code*.
3. From then on they find each other whenever the app is open and both are on the same network.

- *Send photos* and *Send files* send what you pick. *Show my latest screenshot* puts the newest one on top,
  ready to send with one tap. It needs access to your photos, and the rest works without.
- *Send what you copied* sends a link, text or picture you copied. Links and texts from the computer are copied
  when you tap them. *(Comes with the version after 0.4.1.)*
- In other apps press Share and pick *Madara*.
- What you put on the island shows up in the app. Tap it to save and open it: it's in `Downloads/Madara` then.
  Hold it to share or remove it.

**On different networks** install [Tailscale](https://tailscale.com) on both, sign in with the same account,
and scan the code again. It then has the computer's Tailscale address too.

It listens only while it's open, so there's no notification when the computer shares something. Keep it open
until a file is sent.

## Build

With [Android Studio](https://developer.android.com/studio), open this folder. Or with Java 17, Gradle 8.14 and
the Android SDK:

    gradle assembleDebug testDebugUnitTest

`sh android/try.sh <the .apk> <a folder>` tries it in an emulator with a real Madara, and keeps pictures of
its screens. GitHub does that with every change.

## How it's made

It's Java and Android's own views, without AndroidX. The only library is [ZXing](https://github.com/zxing/zxing)'s
core, which reads the code.

| File | What |
| --- | --- |
| `Pairing`, `Sealed`, `Computer`, `Job` | the link: the code, the encryption, sending and fetching. The computer's side is `src/link.rs` |
| `Model`, `Files` | what the app knows, and files in and out |
| `MainActivity`, `ScanActivity`, `ShareActivity` | the screens: the shelf, the camera, and the one in the share menu |

Every request and answer is sealed with ChaCha20-Poly1305 and the key from the code. An answer belongs to one
request, and a request is done once, however often it's sent.

## A release

Android takes an update only from the key that signed the app before. It stays with whoever makes the releases,
and only the signature is here. GitHub builds the app again and attaches it, and both have to match to the byte.

1. Set the version in `Cargo.toml`, and push. The branch `android-build` then has the app, not signed.
2. Sign that one: `python android/sign.py sign <folder with the key> app-release-unsigned.apk android/signature-<version>.bin`
3. Push the signature, and then the tag.
