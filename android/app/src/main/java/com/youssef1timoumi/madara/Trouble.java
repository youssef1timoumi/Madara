package com.youssef1timoumi.madara;

import java.io.IOException;

/** Why something didn't work, in words for whoever uses the app. */
final class Trouble extends IOException {
    enum Kind { AWAY, UNLINKED, NONSENSE, SAID, STOPPED }

    final Kind kind;

    private Trouble(Kind kind, String text) {
        super(text);
        this.kind = kind;
    }

    static Trouble away() {
        return new Trouble(Kind.AWAY, "Can't reach your computer. It has to be on, with Madara running, on the same Wi-Fi or Tailscale.");
    }

    static Trouble unlinked() {
        return new Trouble(Kind.UNLINKED, "Your computer doesn't know this phone any more. Scan its code again.");
    }

    static Trouble nonsense() {
        return new Trouble(Kind.NONSENSE, "Your computer answered something strange.");
    }

    static Trouble said(String why) {
        return new Trouble(Kind.SAID, why.isEmpty() ? "It didn't work." : Character.toUpperCase(why.charAt(0)) + why.substring(1) + ".");
    }

    static Trouble stopped() {
        return new Trouble(Kind.STOPPED, "Stopped.");
    }
}
