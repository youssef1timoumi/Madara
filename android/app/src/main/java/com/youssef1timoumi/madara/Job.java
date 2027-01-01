package com.youssef1timoumi.madara;

import java.io.IOException;
import java.net.Socket;

/** Something that's being done with the computer, and can be stopped from another thread. */
class Job {
    private Socket socket;
    private volatile boolean stopped;

    final boolean isStopped() {
        return stopped;
    }

    final void stop() {
        Socket open;
        synchronized (this) {
            stopped = true;
            open = socket;
        }
        if (open != null) {
            // What waits for it stops waiting. Closing may take a moment, and isn't for the main thread.
            new Thread(() -> close(open)).start();
        }
        synchronized (this) {
            notifyAll();
        }
    }

    final synchronized void uses(Socket now) throws Trouble {
        if (stopped) throw Trouble.stopped();
        socket = now;
    }

    final synchronized void pause(long ms) throws Trouble {
        try {
            if (!stopped) wait(ms);
        } catch (InterruptedException e) {
            stopped = true;
        }
        if (stopped) throw Trouble.stopped();
    }

    /** How much of it is done, from 0 to 1. */
    void part(double part) {}

    private static void close(Socket s) {
        try {
            s.close();
        } catch (IOException ignored) {
            // It's closed either way.
        }
    }
}
