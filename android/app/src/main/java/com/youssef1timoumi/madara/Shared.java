package com.youssef1timoumi.madara;

/** A file on the shelf both share. */
final class Shared {
    final String id;
    final String name;
    final long size;
    /** This phone sent it. */
    final boolean mine;

    Shared(String id, String name, long size, boolean mine) {
        this.id = id;
        this.name = name;
        this.size = size;
        this.mine = mine;
    }
}
