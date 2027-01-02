Madara on your iPhone
=====================

Apple only lets apps from its store on an iPhone, or those you sign yourself. These three scripts do that
with your own Apple Account, which can be a free one. You need iOS 17 or newer, a cable, and ten minutes.

On Windows 10 or 11, open these one after the other. They tell you if something is missing:

    1-set-up.cmd     gets xtool, the program that signs apps
    2-sign-in.cmd    signs in to Apple, and looks whether the account is right
    3-install.cmd    puts Madara on the iPhone that's plugged in

On Linux or a Mac, in a terminal in this folder:

    sh 1-set-up.sh
    sh 2-sign-in.sh
    sh 3-install.sh

With a free account Apple lets the app run for 7 days. Then plug the iPhone in and run the third script again.
Nothing is lost. Apple allows three apps like this on an iPhone at once.

What goes where
---------------

- Your password goes from xtool to Apple. These scripts don't see or keep it. xtool keeps you signed in.
- xtool also asks a public server, ani.sidestore.io, for what makes this computer look like one of Apple's.
  It doesn't get your account or password. It's often busy, and the scripts ask it again. If you had xtool
  already, it may ask another server: 1.27 asks mac-ani.jkcoxson.com.
- Apple keeps your iPhone's number and a certificate in your account, as with any app you'd make.
- xtool is free software by its own makers: https://github.com/xtool-org/xtool

To remove it all: delete the app on the iPhone, and the folders ~/.local/share/madara-iphone and ~/.config/xtool
(in WSL, on Windows).

Signing in fails with -20970? It may not be your password. Read this first:
https://github.com/youssef1timoumi/Madara/blob/main/ios/README.md#signing-in-may-fail-right-now

It didn't work? https://github.com/youssef1timoumi/Madara/issues
