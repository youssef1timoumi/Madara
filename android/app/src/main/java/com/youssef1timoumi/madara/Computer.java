package com.youssef1timoumi.madara;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.nio.ByteBuffer;
import java.nio.channels.FileChannel;
import java.nio.charset.StandardCharsets;
import java.security.GeneralSecurityException;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.Locale;
import java.util.UUID;
import java.util.concurrent.BlockingQueue;
import java.util.concurrent.LinkedBlockingQueue;

/** The linked computer. Its calls wait for the network, and are for other threads than the main one. */
final class Computer {
    private static final int PIECE = 1 << 20;
    /** The most an answer can be: a piece, and what's around it. */
    private static final int MOST = PIECE + (128 << 10);

    /** What's on the shelf, and which state of it that is. */
    static final class Shelf {
        final long rev;
        final List<Shared> items = new ArrayList<>();

        Shelf(long rev) {
            this.rev = rev;
        }
    }

    private static final class Place {
        final String host;
        final int port;

        Place(String host, int port) {
            this.host = host;
            this.port = port;
        }
    }

    private final String phone;
    private volatile Pairing pairing;
    private volatile Place place;
    private volatile String round = "";

    Computer(Pairing pairing, String phone) {
        this.pairing = pairing;
        this.phone = phone;
    }

    // ---- What can be asked ----

    /** Says hello: the pairing as it is now, for it may have moved. */
    Pairing hello(Job job) throws IOException {
        place = null;
        find(job);
        return pairing;
    }

    /** What's on the shelf. With a rev it waits until that's old, or some seconds are over. */
    Shelf list(Long after, Job job) throws IOException {
        JSONObject ask = ask("list");
        put(ask, "wait", after == null ? 0 : 20);
        if (after != null) put(ask, "rev", after);
        JSONObject says = send(ask, new byte[0], 0, job).head;
        Shelf shelf = new Shelf(says.optLong("rev"));
        JSONArray items = says.optJSONArray("items");
        for (int i = 0; items != null && i < items.length(); i++) {
            JSONObject item = items.optJSONObject(i);
            if (item == null || !item.optString("id").matches("[0-9a-fA-F]{32}")) continue;
            shelf.items.add(new Shared(item.optString("id"), item.optString("name"), item.optLong("size"), item.optBoolean("mine"), item.optBoolean("text")));
        }
        return shelf;
    }

    void remove(String id, Job job) throws IOException {
        send(put(ask("drop"), "id", id), new byte[0], 0, job);
    }

    static String newId() {
        return UUID.randomUUID().toString().replace("-", "");
    }

    /** Sends a file, and goes on where it was when the network comes and goes. A text is for the computer to copy. */
    void send(FileChannel file, String name, String id, boolean text, Job job) throws IOException {
        long size = file.size(), at = 0;
        int failures = 0;
        byte[] piece = new byte[PIECE];
        while (true) {
            ByteBuffer room = ByteBuffer.wrap(piece);
            int count = 0;
            while (room.hasRemaining() && at + count < size) {
                int n = file.read(room, at + count);
                if (n < 0) throw Trouble.said("the file changed on the way");
                count += n;
            }
            JSONObject ask = put(put(put(put(ask("put"), "name", name), "id", id), "at", at), "size", size);
            if (text) put(ask, "text", true);
            try {
                JSONObject says = send(ask, piece, count, job).head;
                if (says.optBoolean("done")) break;
                long got = says.optLong("got", -1);
                if (got < 0 || got > size) throw Trouble.nonsense();
                // No further is a failure too, or it could go on forever.
                failures = got > at ? 0 : failures + 1;
                if (failures > 4) throw Trouble.nonsense();
                at = got;
                job.part((double) at / Math.max(size, 1));
            } catch (Trouble t) {
                if (t.kind != Trouble.Kind.AWAY || ++failures > 4) throw t;
                job.pause(failures * 1000L);
            }
        }
        job.part(1);
    }

    /** Fetches a file to a place of the phone's. */
    void fetch(Shared item, File to, Job job) throws IOException {
        File part = new File(to.getPath() + ".part");
        boolean whole = false;
        try (FileOutputStream out = new FileOutputStream(part)) {
            long at = 0;
            int failures = 0;
            while (true) {
                Sealed got;
                try {
                    got = send(put(put(ask("get"), "id", item.id), "at", at), new byte[0], 0, job);
                } catch (Trouble t) {
                    if (t.kind != Trouble.Kind.AWAY || ++failures > 4) throw t;
                    job.pause(failures * 1000L);
                    continue;
                }
                long size = got.head.optLong("size", -1);
                if (size < 0) throw Trouble.nonsense();
                try {
                    out.write(got.body);
                } catch (IOException e) {
                    throw Trouble.said("there's no room on this phone");
                }
                at += got.body.length;
                failures = 0;
                job.part((double) at / Math.max(size, 1));
                if (at >= size) break;
                if (got.body.length == 0) throw Trouble.nonsense();
            }
            out.getFD().sync();
            whole = true;
        } finally {
            if (!whole) part.delete();
        }
        if (!part.renameTo(to)) {
            part.delete();
            throw Trouble.said("the file can't be kept on this phone");
        }
    }

    // ---- How it's asked ----

    private static JSONObject ask(String op) {
        return put(new JSONObject(), "op", op);
    }

    private static JSONObject put(JSONObject to, String name, Object value) {
        try {
            return to.put(name, value);
        } catch (JSONException e) {
            throw new IllegalArgumentException(e);
        }
    }

    private Sealed send(JSONObject ask, byte[] body, int size, Job job) throws IOException {
        for (int tried = 0; ; tried++) {
            if (place == null) find(job);
            Place here = place;
            if (here == null) throw Trouble.away();
            try {
                return post(ask, body, size, here, 40_000, job);
            } catch (Trouble t) {
                if (t.kind != Trouble.Kind.AWAY || tried > 0) throw t;
                // It may have got another address.
                if (place == here) place = null;
            }
        }
    }

    private Sealed post(JSONObject ask, byte[] body, int size, Place to, int patience, Job job) throws IOException {
        for (int i = 0; i < 4; i++) {
            byte[] key = pairing.key;
            byte[] sealed;
            try {
                sealed = Sealed.seal(put(ask, "round", round), body, size, key, Sealed.ASKS);
            } catch (GeneralSecurityException e) {
                throw new IOException(e);
            }
            byte[] answer;
            try {
                answer = http(to, sealed, patience, job);
            } catch (Trouble t) {
                throw t;
            } catch (IOException | RuntimeException e) {
                throw job.isStopped() ? Trouble.stopped() : Trouble.away();
            }
            if (answer == null) throw Trouble.unlinked();
            Sealed says;
            try {
                // Only the computer could say this, and only to what was just asked.
                byte[] about = Arrays.copyOf(Sealed.SAYS, Sealed.SAYS.length + Sealed.NONCE);
                System.arraycopy(sealed, 0, about, Sealed.SAYS.length, Sealed.NONCE);
                says = Sealed.open(answer, key, about);
            } catch (GeneralSecurityException e) {
                throw Trouble.nonsense();
            }
            round = says.head.optString("round");
            if (says.head.optBoolean("again")) continue;
            if (!says.head.optBoolean("ok")) throw Trouble.said(says.head.optString("why"));
            return says;
        }
        throw Trouble.away();
    }

    /** One request: the answer, or null if it doesn't know the key. */
    private static byte[] http(Place to, byte[] sealed, int patience, Job job) throws IOException {
        try (Socket s = new Socket()) {
            job.uses(s);
            s.setTcpNoDelay(true);
            s.connect(new InetSocketAddress(to.host, to.port), 4000);
            s.setSoTimeout(patience);
            String head = "POST /v1 HTTP/1.1\r\nHost: " + to.host + "\r\nContent-Type: application/octet-stream\r\nContent-Length: " + sealed.length + "\r\n\r\n";
            s.getOutputStream().write(head.getBytes(StandardCharsets.US_ASCII));
            s.getOutputStream().write(sealed);
            InputStream in = new java.io.BufferedInputStream(s.getInputStream(), 64 << 10);
            String first = line(in);
            int size = -1;
            for (String line = line(in); !line.isEmpty(); line = line(in)) {
                int colon = line.indexOf(':');
                if (colon > 0 && line.substring(0, colon).trim().toLowerCase(Locale.ROOT).equals("content-length")) {
                    size = Integer.parseInt(line.substring(colon + 1).trim());
                }
            }
            if (!first.matches("HTTP/1\\.[01] 200.*")) return null;
            if (size < 0 || size > MOST) throw new IOException("not as it should be");
            byte[] out = new byte[size];
            for (int at = 0; at < size; ) {
                int n = in.read(out, at, size - at);
                if (n < 0) throw new IOException("it ended early");
                at += n;
            }
            return out;
        } finally {
            job.uses(null);
        }
    }

    private static String line(InputStream in) throws IOException {
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        while (out.size() < 4096) {
            int b = in.read();
            if (b < 0) throw new IOException("it ended early");
            if (b == '\n') return out.toString("UTF-8").trim();
            out.write(b);
        }
        throw new IOException("not as it should be");
    }

    /** Looks everywhere it may be at once: the first that answers with the key is it. */
    private synchronized void find(Job job) throws IOException {
        if (place != null) return;
        Pairing p = pairing;
        List<Place> usual = new ArrayList<>(), others = new ArrayList<>();
        for (String host : p.hosts) {
            usual.add(new Place(host, p.port));
            for (int port : Pairing.PORTS) if (port != p.port) others.add(new Place(host, port));
        }
        boolean refused = false;
        for (List<Place> places : Arrays.asList(usual, others)) {
            BlockingQueue<Object[]> answers = new LinkedBlockingQueue<>();
            List<Job> looks = new ArrayList<>();
            for (Place at : places) {
                Job look = new Job();
                looks.add(look);
                new Thread(() -> {
                    Object said;
                    try {
                        said = post(put(ask("hello"), "name", phone), new byte[0], 0, at, 4000, look).head;
                    } catch (IOException | RuntimeException e) {
                        said = e;
                    }
                    answers.add(new Object[] {at, said});
                }).start();
            }
            try {
                long end = System.nanoTime() + 9_000_000_000L;
                for (int left = places.size(); left > 0 && System.nanoTime() < end; ) {
                    if (job.isStopped()) throw Trouble.stopped();
                    Object[] answer = answers.poll(200, java.util.concurrent.TimeUnit.MILLISECONDS);
                    if (answer == null) continue;
                    left--;
                    if (answer[1] instanceof JSONObject) {
                        JSONObject says = (JSONObject) answer[1];
                        Place at = (Place) answer[0];
                        pairing = p.moved(at.port, says.optString("name", p.name), Pairing.strings(says.optJSONArray("hosts")));
                        place = at;
                        return;
                    }
                    if (answer[1] instanceof Trouble && ((Trouble) answer[1]).kind == Trouble.Kind.UNLINKED) refused = true;
                }
            } catch (InterruptedException e) {
                throw Trouble.stopped();
            } finally {
                looks.forEach(Job::stop);
            }
            // It's there, and doesn't know the key.
            if (refused) throw Trouble.unlinked();
        }
        throw Trouble.away();
    }
}
