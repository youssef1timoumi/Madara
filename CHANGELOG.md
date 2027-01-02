# Changelog

## 0.4.2

- What you copied goes to your phone and back: links, text and pictures. On the computer press *Paste* on the *Phone* page, or drag text or a link onto the island. On the phone press *Paste* (*Send what you copied* on Android). On the other side, one press copies it there.
- On the iPhone, *Madara* is in the share menu for links and text too, as it was on Android.
- Live Photos can be sent from the iPhone. It said that the file couldn't be saved.

**Windows 10 and 11:** quit Madara, download the new `.exe` and open it. Nothing to install. It isn't signed, so Windows may ask first: *More info*, then *Run anyway*.
**Linux:** `.deb` for Debian, Ubuntu and Mint; `.rpm` for Fedora and openSUSE; `.pkg.tar.zst` for Arch; `.apk` for Alpine, without *android* in its name; `.tar.gz` for the rest.
**Android 10 and newer:** open the file that ends in `android.apk` on the phone, and allow your browser to install it.
**iPhone, iOS 17 and newer:** unpack the file that ends in `iphone.zip` on your computer and run its three scripts, which sign the app with your own Apple Account and install it. With a free account that's again every 7 days. [Step by step](https://github.com/youssef1timoumi/Madara/blob/main/ios/README.md)

## 0.4.1

- *Clear* on the notifications page is now *Clear all*, and easier to see.

**Windows 10 and 11:** quit Madara, download the new `.exe` and open it. Nothing to install. It isn't signed, so Windows may ask first: *More info*, then *Run anyway*.
**Linux:** `.deb` for Debian, Ubuntu and Mint; `.rpm` for Fedora and openSUSE; `.pkg.tar.zst` for Arch; `.apk` for Alpine, without *android* in its name; `.tar.gz` for the rest.
**Android 10 and newer:** open the file that ends in `android.apk` on the phone, and allow your browser to install it.
**iPhone, iOS 17 and newer:** unpack the file that ends in `iphone.zip` on your computer and run its three scripts, which sign the app with your own Apple Account and install it. With a free account that's again every 7 days. [Step by step](https://github.com/youssef1timoumi/Madara/blob/main/ios/README.md)

## 0.4.0

- Share files with your phone, both ways (on Windows): there's an app for Android and one for iPhone. Press *Show code* on the new *Phone* page and scan it. Then drag files onto the island, paste them or take a screenshot there, and they're on the phone. From the phone, send photos, files or your latest screenshot, or pick *Madara* in any app's share menu. Files go straight over your Wi-Fi, encrypted.
- Notifications look different: a card in the app's colors drops out of the island, with the icon jumping in and two lines of the text. What you haven't seen yet from the same app lies under it: point at the card to spread it out. Two buttons on the card: × removes it, and the arrow puts it away but keeps it in the list.
- The notifications page has one pile for each app. Point at a pile or press it to see all of it. It keeps the last 50 instead of 20, and scrolls. The × removes one, or a whole pile.
- On Windows, apps that give their notifications no icon show the one from the start menu instead of a letter.
- At the left and right of the screen, the dots for the microphone and camera are above the eyes.
- The face does things by itself now and then: it says a word, follows your pointer, winks, looks around, yawns, juggles its eyes, falls in love or gets dizzy. *Eyes play* in the settings sets how often.
- It stays above other windows. Something could push it behind them, and it stayed there.

**Windows 10 and 11:** quit Madara, download the new `.exe` and open it. Nothing to install. It isn't signed, so Windows may ask first: *More info*, then *Run anyway*.
**Linux:** `.deb` for Debian, Ubuntu and Mint; `.rpm` for Fedora and openSUSE; `.pkg.tar.zst` for Arch; `.apk` for Alpine, without *android* in its name; `.tar.gz` for the rest.
**Android 10 and newer:** open the file that ends in `android.apk` on the phone, and allow your browser to install it.
**iPhone, iOS 17 and newer:** unpack the file that ends in `iphone.zip` on your computer and run its three scripts, which sign the app with your own Apple Account and install it. With a free account that's again every 7 days. [Step by step](https://github.com/youssef1timoumi/Madara/blob/main/ios/README.md)

## 0.3.0

- With nothing playing the island has a small face instead of being a plain black block. Its eyes are open and blink while you use the computer. After 30 seconds without the mouse or a key it falls asleep, and it wakes up when you're back. (On Wayland it can't tell, and sleeps.)
- When it starts, and every hour, it waves and says hi. It doesn't while music plays, in full screen, or while an app uses the microphone or a camera, and *Say hi now and then* in the settings turns it off.
- A song that's paused leaves after three seconds. Open the island and it's still there to go on with.
- With lyrics on, the next song's lyrics come right away, and a small mark on the cover says that it's another song. Its name follows as soon as nobody sings for a while.
- A song wakes the face up: its eyes open, and the cover jumps out in their place. One line of the lyrics makes way for the next word by word.
- Slowed and sped-up songs no longer get lyrics at the original's speed when somebody saved those with the edit's length.
- If a song's lyrics are too early or too late, move them right under the lyrics: a tenth of a second a press, or with the wheel. Pressing the text sets them back. It was in the settings before.
- Quick controls: a row under the player turns Wi-Fi, the hotspot (on Windows) and flight mode on and off, sets the screen's brightness and opens the Bluetooth settings. Flight mode on Windows is Windows' own. On the other pages Wi-Fi is beside the date. What a computer doesn't have isn't shown.
- *Animations* in the settings: as Windows has them, always, or never.
- The settings window always fits the screen.

**Windows 10 and 11:** quit Madara, download the new `.exe` and open it. Nothing to install. It isn't signed, so Windows may ask first: *More info*, then *Run anyway*.
**Linux:** `.deb` for Debian, Ubuntu and Mint; `.rpm` for Fedora and openSUSE; `.pkg.tar.zst` for Arch; `.apk` for Alpine; `.tar.gz` for the rest.

## 0.2.0

- A page for sound: every speaker, headphone or screen you can play on, with the apps that play there. Drag an app to another output to move it, say music to the speakers and a call to the headphones. Press an app for its volume, or an output to give it one of eight icons.
- *Battery percentage* in the settings shows the charge as a number inside the battery.
- See who's listening or watching: a yellow dot while an app uses the microphone, a red one for the camera, and a pop-up with the app's name. Open the island to mute the microphone.
- On Windows, *Hide Windows' own pop-ups* in the settings leaves notifications to Madara alone. Their sounds still play, and they stay in the notification center.
- While lyrics show, a notification swings its app's icon beside them instead of a bell, so you see who it's from.
- Songs, videos and mixes without lyrics, and long breaks in a song, show notifications in full.
- On Windows, pressing a notification brings its app to the front, also when it was open behind another window.
- A song without an artist's name says it has no lyrics, instead of that there's no connection.

**Windows 10 and 11:** quit Madara, download the new `.exe` and open it. Nothing to install. It isn't signed, so Windows may ask first: *More info*, then *Run anyway*.
**Linux:** `.deb` for Debian, Ubuntu and Mint; `.rpm` for Fedora and openSUSE; `.pkg.tar.zst` for Arch; `.apk` for Alpine; `.tar.gz` for the rest.

## 0.1.1

- The Windows app opens again: the 0.1.0 download closed as soon as it started.

New here? Madara is a live island for the edge of your screen: music, lyrics that light up as they're sung, notifications and a calendar.

**Windows 10 and 11:** download the `.exe` and open it. Nothing to install.
**Linux:** `.deb` for Debian, Ubuntu and Mint; `.rpm` for Fedora and openSUSE; `.pkg.tar.zst` for Arch; `.apk` for Alpine; `.tar.gz` for the rest.

## 0.1.0

The first release, for Windows and Linux.

- A notch on any edge of the screen, with the cover of the song that's playing. Drag it where you like, or let it float.
- Open it for the player: seek, previous, play, next and volume, for whatever app is playing.
- Lyrics that light up word by word, in the panel and beside the cover. They follow slowed and sped-up edits, and you can shift them per song.
- Notifications as they arrive, and the latest three in one place. While lyrics show, only a small bell rings.
- A calendar to mark days in, with a reason, and a reminder on the day.
- Short pop-ups for song changes, volume and charging.

**Windows 10 and 11:** download the `.exe` and open it. Nothing to install.
**Linux:** `.deb` for Debian, Ubuntu and Mint; `.rpm` for Fedora and openSUSE; `.pkg.tar.zst` for Arch; `.apk` for Alpine; `.tar.gz` for the rest.
