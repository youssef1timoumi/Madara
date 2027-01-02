package com.youssef1timoumi.madara;

import android.content.Context;
import android.content.SharedPreferences;
import android.net.Uri;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;
import android.provider.Settings;

import java.io.File;
import java.io.IOException;
import java.util.ArrayList;
import java.util.Collections;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.function.Consumer;

/** What the app knows, for all of its screens. Only the main thread touches it. */
final class Model {
    enum Link { LOOKING, HERE, AWAY }

    interface Watcher {
        /** Something changed. */
        void changed();
        /** Only how much of the files is done. */
        void moved();
        void trouble(String text);
    }

    /** A file on its way to the computer. */
    static final class Sending extends Job {
        final String id = Computer.newId();
        /** It's no file, but what was copied or shared as text. */
        final boolean text;
        double part;
        boolean done;
        String trouble;
        private final Model model;

        private Sending(Model model, boolean text) {
            this.model = model;
            this.text = text;
        }

        @Override
        void part(double now) {
            model.main.post(() -> {
                part = Math.max(part, now);
                model.tellMoved();
            });
        }
    }

    /** A file on its way here. */
    private static final class Fetching extends Job {
        private final Model model;
        private final List<Consumer<File>> then = new ArrayList<>();
        double part;

        private Fetching(Model model) {
            this.model = model;
        }

        @Override
        void part(double now) {
            model.main.post(() -> {
                part = now;
                model.tellMoved();
            });
        }
    }

    private static Model one;

    static Model of(Context c) {
        if (one == null) one = new Model(c.getApplicationContext());
        return one;
    }

    private final Context context;
    private final Handler main = new Handler(Looper.getMainLooper());
    /** Files go a few at a time; the computer takes no more than some at once. */
    private final ExecutorService files = Executors.newFixedThreadPool(3);
    private final ExecutorService small = Executors.newCachedThreadPool();
    private final SharedPreferences kept, saved;
    private final List<Watcher> watchers = new ArrayList<>();
    private final Map<String, Fetching> fetching = new HashMap<>();
    private final List<String> failed = new ArrayList<>();
    private Computer computer;
    private Job listening;
    private boolean active;

    Pairing pairing;
    Link link = Link.LOOKING;
    List<Shared> items = Collections.emptyList();
    final List<Sending> sending = new ArrayList<>();

    private Model(Context c) {
        context = c;
        kept = c.getSharedPreferences("link", Context.MODE_PRIVATE);
        saved = c.getSharedPreferences("saved", Context.MODE_PRIVATE);
        pairing = Pairing.kept(kept.getString("link", ""));
        small.execute(() -> Files.tidy(context));
        connect();
    }

    private void connect() {
        String name = Settings.Global.getString(context.getContentResolver(), Settings.Global.DEVICE_NAME);
        computer = pairing == null ? null : new Computer(pairing, name == null || name.trim().isEmpty() ? Build.MODEL : name);
    }

    void watch(Watcher w) {
        watchers.add(w);
    }

    void unwatch(Watcher w) {
        watchers.remove(w);
    }

    private void tell() {
        new ArrayList<>(watchers).forEach(Watcher::changed);
    }

    private void tellMoved() {
        new ArrayList<>(watchers).forEach(Watcher::moved);
    }

    void trouble(String text) {
        new ArrayList<>(watchers).forEach(w -> w.trouble(text));
    }

    // ---- The link ----

    /** Links the computer whose code this is; false if it's another code. */
    boolean scanned(String text) {
        Pairing found = Pairing.read(text);
        if (found == null) return false;
        // The same computer again keeps what's here.
        if (pairing == null || !java.util.Arrays.equals(found.key, pairing.key)) forget();
        keep(found);
        connect();
        link = Link.LOOKING;
        listen();
        tell();
        return true;
    }

    void unlink() {
        forget();
        keep(null);
        connect();
        listen();
        tell();
    }

    private void forget() {
        sending.forEach(Job::stop);
        fetching.values().forEach(Job::stop);
        sending.clear();
        fetching.clear();
        failed.clear();
        items = Collections.emptyList();
        saved.edit().clear().apply();
        small.execute(() -> Files.sweep(context, Collections.emptyList()));
    }

    private void keep(Pairing now) {
        if (now == null ? pairing == null : now.same(pairing)) return;
        pairing = now;
        kept.edit().putString("link", now == null ? "" : now.keep()).apply();
    }

    void active(boolean on) {
        if (on == active) return;
        active = on;
        listen();
    }

    void retry() {
        link = Link.LOOKING;
        failed.clear();
        listen();
        tell();
    }

    /** Hears of changes as long as the app is open. */
    private void listen() {
        if (listening != null) listening.stop();
        listening = null;
        Computer with = computer;
        if (!active || with == null) return;
        if (link == Link.AWAY) link = Link.LOOKING;
        Job job = listening = new Job();
        small.execute(() -> {
            Long rev = null;
            while (!job.isStopped()) {
                try {
                    if (rev == null) {
                        Pairing now = with.hello(job);
                        main.post(() -> {
                            if (job.isStopped()) return;
                            keep(now);
                            tell();
                        });
                    }
                    Computer.Shelf shelf = with.list(rev, job);
                    rev = shelf.rev;
                    main.post(() -> {
                        if (!job.isStopped()) show(shelf.items);
                    });
                } catch (IOException e) {
                    if (job.isStopped()) return;
                    boolean over = e instanceof Trouble && ((Trouble) e).kind == Trouble.Kind.UNLINKED;
                    rev = null;
                    main.post(() -> {
                        if (job.isStopped()) return;
                        link = Link.AWAY;
                        tell();
                        if (over) trouble(e.getMessage());
                    });
                    if (over) return;
                    try {
                        job.pause(4000);
                    } catch (Trouble stopped) {
                        return;
                    }
                }
            }
        });
    }

    private void show(List<Shared> now) {
        link = Link.HERE;
        items = now;
        for (Shared item : now) {
            // Pictures come by themselves, to be seen here, and texts to be copied at once.
            boolean wanted = item.text || !item.mine && Files.isPicture(item.name) && item.size < 20_000_000;
            if (wanted && !here(item) && !failed.contains(item.id)) fetch(item, f -> {});
        }
        small.execute(() -> Files.sweep(context, now));
        tell();
    }

    // ---- Files ----

    /** A file that came, or null. */
    File file(Shared item) {
        File f = Files.inbox(context, item);
        return f.isFile() ? f : null;
    }

    private boolean here(Shared item) {
        return file(item) != null;
    }

    /** How much of a file came, or less than nothing if it isn't on its way. */
    double coming(Shared item) {
        Fetching f = fetching.get(item.id);
        return f == null ? -1 : f.part;
    }

    /** Opens what's picked at once, as it may not be read later, and sends one after the other. */
    List<Sending> send(List<Uri> uris, String text) {
        List<Sending> all = new ArrayList<>();
        Computer with = computer;
        if (with == null) return all;
        for (Uri uri : uris) all.add(send(with, uri, null));
        if (uris.isEmpty() && text != null) all.add(send(with, null, text));
        tell();
        return all;
    }

    private Sending send(Computer with, Uri uri, String text) {
        Sending job = new Sending(this, uri == null);
        sending.add(job);
        // Reading the name and opening it may take a while, for a file that isn't on this phone.
        java.util.concurrent.Future<Files.Out> open = small.submit(() -> uri == null ? Files.text(context, text) : Files.open(context, uri));
        files.execute(() -> {
            String trouble = null;
            try (Files.Out out = open.get()) {
                with.send(out.channel, out.name, job.id, job.text, job);
            } catch (java.util.concurrent.ExecutionException e) {
                trouble = e.getCause() instanceof Trouble ? e.getCause().getMessage() : "It can't be read.";
            } catch (InterruptedException e) {
                trouble = "It was stopped.";
            } catch (IOException e) {
                trouble = e instanceof Trouble ? e.getMessage() : "It can't be read.";
            }
            if (job.isStopped()) {
                try {
                    with.remove(job.id, new Job());
                } catch (IOException ignored) {
                    // The computer forgets it by itself.
                }
            }
            String why = job.isStopped() ? null : trouble;
            main.post(() -> {
                job.done = why == null && !job.isStopped();
                job.trouble = why;
                sending.remove(job);
                tell();
                if (why != null) trouble(why);
            });
        });
        return job;
    }

    /** Fetches a file to this app, once. */
    void fetch(Shared item, Consumer<File> then) {
        File file = file(item);
        if (file != null) {
            then.accept(file);
            return;
        }
        Computer with = computer;
        if (with == null) return;
        Fetching going = fetching.get(item.id);
        if (going != null) {
            going.then.add(then);
            return;
        }
        Fetching job = new Fetching(this);
        job.then.add(then);
        fetching.put(item.id, job);
        tell();
        files.execute(() -> {
            String trouble = null;
            File to = Files.inbox(context, item);
            try {
                with.fetch(item, to, job);
            } catch (IOException e) {
                trouble = e instanceof Trouble ? e.getMessage() : "It couldn't be fetched.";
            }
            String why = trouble;
            main.post(() -> {
                if (fetching.get(item.id) == job) fetching.remove(item.id);
                tell();
                if (job.isStopped()) return;
                if (why == null) {
                    job.then.forEach(t -> t.accept(to));
                } else {
                    // It isn't asked for again by itself.
                    failed.add(item.id);
                    trouble(why);
                }
            });
        });
    }

    /** Fetches a file and saves it in Downloads, if it isn't there: then it can be opened and shared. */
    void save(Shared item, Consumer<Uri> then) {
        small.execute(() -> {
            String before = saved.getString(item.id, null);
            Uri there = before == null ? null : Uri.parse(before);
            boolean still = there != null && Files.exists(context, there);
            main.post(() -> {
                if (still) {
                    then.accept(there);
                    return;
                }
                fetch(item, file -> small.execute(() -> {
                    try {
                        Uri uri = Files.save(context, file, item.name);
                        saved.edit().putString(item.id, uri.toString()).apply();
                        main.post(() -> {
                            tell();
                            then.accept(uri);
                        });
                    } catch (IOException e) {
                        main.post(() -> trouble(e.getMessage()));
                    }
                }));
            });
        });
    }

    boolean isSaved(Shared item) {
        return saved.contains(item.id);
    }

    void remove(Shared item) {
        Computer with = computer;
        if (with == null) return;
        Fetching going = fetching.remove(item.id);
        if (going != null) going.stop();
        items = new ArrayList<>(items);
        items.remove(item);
        tell();
        small.execute(() -> {
            try {
                with.remove(item.id, new Job());
            } catch (IOException e) {
                main.post(() -> trouble(e instanceof Trouble ? e.getMessage() : "It couldn't be removed."));
            }
        });
    }
}
