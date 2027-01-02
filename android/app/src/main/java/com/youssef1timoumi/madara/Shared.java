package com.youssef1timoumi.madara;

/** A file on the shelf both share. */
final class Shared {
    final String id;
    final String name;
    final long size;
    /** This phone sent it. */
    final boolean mine;
    /** It's what was copied, to be copied again here. Its name is how it begins. */
    final boolean text;

    Shared(String id, String name, long size, boolean mine, boolean text) {
        this.id = id;
        this.name = name;
        this.size = size;
        this.mine = mine;
        this.text = text;
    }

    boolean isLink() {
        return text && name.matches("(?i)https?://\\S+");
    }
}
