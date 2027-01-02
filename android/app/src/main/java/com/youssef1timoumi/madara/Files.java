package com.youssef1timoumi.madara;

import android.content.ContentResolver;
import android.content.ContentUris;
import android.content.ContentValues;
import android.content.Context;
import android.database.Cursor;
import android.net.Uri;
import android.os.Environment;
import android.os.ParcelFileDescriptor;
import android.provider.MediaStore;
import android.provider.OpenableColumns;
import android.system.Os;
import android.system.OsConstants;
import android.webkit.MimeTypeMap;

import java.io.Closeable;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.channels.FileChannel;
import java.nio.charset.StandardCharsets;
import java.util.List;
import java.util.Locale;

/** Files on their way in and out. */
final class Files {
    private Files() {}

    /** A file to send: open, as others may only be read for as long as they're shown. */
    static final class Out implements Closeable {
        final String name;
        final FileChannel channel;
        private final Closeable open;
        private final File copy;

        private Out(String name, FileChannel channel, Closeable open, File copy) {
            this.name = name;
            this.channel = channel;
            this.open = open;
            this.copy = copy;
        }

        @Override
        public void close() {
            try {
                channel.close();
                open.close();
            } catch (IOException ignored) {
                // It was only read.
            }
            if (copy != null) copy.delete();
        }
    }

    private static File outbox(Context c) {
        File dir = new File(c.getCacheDir(), "out");
        dir.mkdirs();
        return dir;
    }

    /** What was left when the app was closed on the way. */
    static void tidy(Context c) {
        File[] left = outbox(c).listFiles();
        for (File f : left == null ? new File[0] : left) f.delete();
    }

    static Out open(Context c, Uri uri) throws IOException {
        // Never this app's own files, which another app could ask it to send.
        if (!ContentResolver.SCHEME_CONTENT.equals(uri.getScheme())) throw Trouble.said("that can't be read");
        String name = name(c, uri);
        try {
            ParcelFileDescriptor file = c.getContentResolver().openFileDescriptor(uri, "r");
            if (file != null) {
                if (file.getStatSize() >= 0 && seeks(file)) return new Out(name, new FileInputStream(file.getFileDescriptor()).getChannel(), file, null);
                file.close();
            }
            // It comes as it's read, maybe from the internet: a copy can be read twice.
            try (InputStream in = c.getContentResolver().openInputStream(uri)) {
                if (in == null) throw Trouble.said("that can't be read");
                return copy(c, name, in);
            }
        } catch (Trouble t) {
            throw t;
        } catch (IOException | RuntimeException e) {
            throw Trouble.said("\"" + name + "\" can't be read");
        }
    }

    /** A text that's shared, as a file. */
    static Out text(Context c, String text) throws IOException {
        return copy(c, "Text.txt", new java.io.ByteArrayInputStream(text.getBytes(StandardCharsets.UTF_8)));
    }

    private static Out copy(Context c, String name, InputStream in) throws IOException {
        File copy = File.createTempFile("out", null, outbox(c));
        try (OutputStream out = new FileOutputStream(copy)) {
            pour(in, out);
        } catch (IOException e) {
            copy.delete();
            throw e;
        }
        FileInputStream back = new FileInputStream(copy);
        return new Out(name, back.getChannel(), back, copy);
    }

    private static boolean seeks(ParcelFileDescriptor file) {
        try {
            Os.lseek(file.getFileDescriptor(), 0, OsConstants.SEEK_SET);
            return true;
        } catch (android.system.ErrnoException e) {
            return false;
        }
    }

    private static void pour(InputStream in, OutputStream out) throws IOException {
        byte[] piece = new byte[64 << 10];
        for (int n = in.read(piece); n >= 0; n = in.read(piece)) out.write(piece, 0, n);
    }

    private static String name(Context c, Uri uri) {
        String name = null;
        try (Cursor all = c.getContentResolver().query(uri, new String[] {OpenableColumns.DISPLAY_NAME}, null, null, null)) {
            if (all != null && all.moveToFirst()) name = all.getString(0);
        } catch (RuntimeException ignored) {
            // Some apps don't say.
        }
        if (name == null || name.isEmpty()) name = uri.getLastPathSegment();
        if (name == null || name.isEmpty()) name = "File";
        name = name.substring(name.lastIndexOf('/') + 1);
        if (name.indexOf('.') < 0) {
            String end = MimeTypeMap.getSingleton().getExtensionFromMimeType(c.getContentResolver().getType(uri));
            if (end != null) name += "." + end;
        }
        return name;
    }

    // ---- From the computer ----

    private static File inbox(Context c) {
        return new File(c.getCacheDir(), "in");
    }

    /** Where a file from the computer goes before it's saved. */
    static File inbox(Context c, Shared item) {
        inbox(c).mkdirs();
        return new File(inbox(c), item.id.toLowerCase(Locale.ROOT));
    }

    /** Files that left the shelf leave this app, too. What was saved stays. */
    static void sweep(Context c, List<Shared> keep) {
        File[] all = inbox(c).listFiles();
        for (File f : all == null ? new File[0] : all) {
            boolean there = false;
            for (Shared item : keep) there |= f.getName().startsWith(item.id.toLowerCase(Locale.ROOT));
            if (!there) f.delete();
        }
    }

    static String type(String name) {
        int dot = name.lastIndexOf('.');
        String type = dot < 0 ? null : MimeTypeMap.getSingleton().getMimeTypeFromExtension(name.substring(dot + 1).toLowerCase(Locale.ROOT));
        return type == null ? "application/octet-stream" : type;
    }

    static boolean isPicture(String name) {
        return type(name).startsWith("image/");
    }

    static String read(File file) throws IOException {
        return new String(java.nio.file.Files.readAllBytes(file.toPath()), StandardCharsets.UTF_8);
    }

    /** Puts a file in Downloads, in a folder of Madara's. */
    static Uri save(Context c, File file, String name) throws IOException {
        ContentResolver all = c.getContentResolver();
        ContentValues about = new ContentValues();
        about.put(MediaStore.Downloads.DISPLAY_NAME, name.replaceAll("[\\\\/:*?\"<>|\\p{Cntrl}]", "_"));
        about.put(MediaStore.Downloads.MIME_TYPE, type(name));
        about.put(MediaStore.Downloads.RELATIVE_PATH, Environment.DIRECTORY_DOWNLOADS + "/Madara");
        about.put(MediaStore.Downloads.IS_PENDING, 1);
        Uri to = null;
        try {
            to = all.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, about);
            if (to == null) throw new IOException("no place for it");
            try (InputStream in = new FileInputStream(file); OutputStream out = all.openOutputStream(to)) {
                if (out == null) throw new IOException("no place for it");
                pour(in, out);
            }
            about.clear();
            about.put(MediaStore.Downloads.IS_PENDING, 0);
            all.update(to, about, null, null);
            return to;
        } catch (IOException | RuntimeException e) {
            if (to != null) all.delete(to, null, null);
            throw Trouble.said("it couldn't be saved in Downloads");
        }
    }

    static boolean exists(Context c, Uri uri) {
        try (ParcelFileDescriptor file = c.getContentResolver().openFileDescriptor(uri, "r")) {
            return file != null;
        } catch (IOException | RuntimeException e) {
            return false;
        }
    }

    // ---- The latest screenshot ----

    static final class Screenshot {
        final Uri uri;
        final long at;

        private Screenshot(Uri uri, long at) {
            this.uri = uri;
            this.at = at;
        }
    }

    static Screenshot latest(Context c) {
        String[] what = {MediaStore.Images.Media._ID, MediaStore.Images.Media.DATE_ADDED};
        String where = MediaStore.Images.Media.RELATIVE_PATH + " LIKE ?";
        try (Cursor all = c.getContentResolver().query(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, what, where, new String[] {"%Screenshots%"},
                MediaStore.Images.Media.DATE_ADDED + " DESC")) {
            if (all == null || !all.moveToFirst()) return null;
            return new Screenshot(ContentUris.withAppendedId(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, all.getLong(0)), all.getLong(1) * 1000);
        } catch (RuntimeException e) {
            return null;
        }
    }
}
