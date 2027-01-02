package com.youssef1timoumi.madara;

import android.Manifest;
import android.app.Activity;
import android.app.AlertDialog;
import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.database.ContentObserver;
import android.graphics.Bitmap;
import android.graphics.Color;
import android.graphics.ImageDecoder;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.provider.MediaStore;
import android.provider.Settings;
import android.text.format.DateUtils;
import android.text.format.Formatter;
import android.util.LruCache;
import android.util.Size;
import android.view.Gravity;
import android.view.HapticFeedbackConstants;
import android.view.View;
import android.view.WindowManager;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.PopupMenu;
import android.widget.ScrollView;
import android.widget.TextView;
import android.widget.Toast;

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

/** How to link the computer, and then what both share. */
public final class MainActivity extends Activity implements Model.Watcher {
    private static final int SCAN = 1, PICK = 2, ALLOW = 3;

    private Model model;
    private final ExecutorService painter = Executors.newFixedThreadPool(2);
    private final Handler main = new Handler(Looper.getMainLooper());
    private final LruCache<String, Bitmap> pictures = new LruCache<>(60);
    private final Map<String, Ring> rings = new HashMap<>();
    private final Map<String, TextView> parts = new HashMap<>();
    private Files.Screenshot latest;
    private boolean asked;
    private ScrollView scroll;
    private LinearLayout page;
    private Eyes eyes;

    private final ContentObserver photos = new ContentObserver(main) {
        @Override
        public void onChange(boolean self) {
            look();
        }
    };

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        model = Model.of(this);
        scroll = new ScrollView(this);
        scroll.setFillViewport(true);
        scroll.setVerticalScrollBarEnabled(false);
        scroll.setClipToPadding(false);
        scroll.setBackgroundColor(Color.BLACK);
        Ui.inside(scroll, 18);
        page = Ui.column(this);
        scroll.addView(page);
        setContentView(scroll);
        if (state == null) linked(getIntent());
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        linked(intent);
    }

    /** The phone's own camera opens the code's link with this. Others could too, so it's asked. */
    private void linked(Intent intent) {
        Uri code = intent.getData();
        if (!Intent.ACTION_VIEW.equals(intent.getAction()) || code == null) return;
        Pairing found = Pairing.read(code.toString());
        if (found == null) {
            otherCode();
            return;
        }
        new AlertDialog.Builder(this).setTitle("Link this computer?")
                .setMessage("Files you send go to " + found.hosts.get(0) + ". Link it only if you just scanned the code on your own computer.")
                .setPositiveButton("Link", (d, w) -> model.scanned(code.toString())).setNegativeButton("Cancel", null).show();
    }

    private void otherCode() {
        Ui.tell(this, "Another code", "That's not a code from Madara. It's on the Phone page on your computer, when you press \"Show code\".");
    }

    @Override
    protected void onStart() {
        super.onStart();
        model.watch(this);
        model.active(true);
        getContentResolver().registerContentObserver(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, true, photos);
        look();
        changed();
    }

    @Override
    protected void onStop() {
        super.onStop();
        getContentResolver().unregisterContentObserver(photos);
        model.unwatch(this);
        model.active(false);
    }

    @Override
    protected void onDestroy() {
        super.onDestroy();
        painter.shutdown();
    }

    @Override
    public void trouble(String text) {
        Ui.tell(this, "That didn't work", text);
    }

    @Override
    public void moved() {
        for (Model.Sending s : model.sending) {
            Ring ring = rings.get(s.id);
            if (ring != null) ring.part(s.part);
            TextView text = parts.get(s.id);
            if (text != null) text.setText("Sending… " + Math.round(s.part * 100) + "%");
        }
        for (Shared item : model.items) {
            Ring ring = rings.get(item.id);
            if (ring != null) ring.part(Math.max(0, model.coming(item)));
        }
    }

    @Override
    public void changed() {
        if (model.sending.isEmpty()) getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        else getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        rings.clear();
        parts.clear();
        Eyes before = eyes;
        page.removeAllViews();
        if (model.pairing == null) {
            welcome();
            return;
        }
        head(before);
        screenshot();
        LinearLayout two = Ui.row(this);
        two.addView(big("Send photos", R.drawable.ic_photos, v -> pick(true)), Ui.rest(this, 0, 6));
        two.addView(big("Send files", R.drawable.ic_folder, v -> pick(false)), Ui.rest(this, 6, 0));
        page.addView(two, Ui.at(this, Ui.FILL, Ui.WRAP, 0, 12, 0, 0));
        page.addView(copied(), Ui.at(this, Ui.FILL, Ui.WRAP, 0, 12, 0, 0));
        for (Model.Sending s : model.sending) page.addView(sending(s), Ui.at(this, Ui.FILL, Ui.WRAP, 0, 12, 0, 0));
        shelf("From your computer", false);
        shelf("From this phone", true);
        if (model.items.isEmpty() && model.sending.isEmpty()) {
            TextView none = Ui.text(this, "Nothing shared yet", 17, Color.WHITE, true);
            none.setGravity(Gravity.CENTER);
            page.addView(none, Ui.at(this, Ui.FILL, Ui.WRAP, 0, 44, 0, 0));
            TextView how = Ui.text(this, "Drop a file, a link or text on Madara on your computer and it shows up here. In other apps, use Share and pick Madara.", 14, Ui.SOFT, false);
            how.setGravity(Gravity.CENTER);
            page.addView(how, Ui.at(this, Ui.FILL, Ui.WRAP, 24, 6, 24, 24));
        }
        moved();
    }

    // ---- Before it's linked ----

    private void welcome() {
        eyes = null;
        page.setGravity(Gravity.CENTER_HORIZONTAL);
        page.addView(new View(this), new LinearLayout.LayoutParams(1, 0, 1));
        FrameLayout face = new FrameLayout(this);
        face.setBackground(Ui.round(this, Ui.CARD, 60));
        face.setPadding(Ui.dp(this, 34), Ui.dp(this, 26), Ui.dp(this, 34), Ui.dp(this, 26));
        Eyes big = new Eyes(this, 2.6f);
        big.awake(true);
        face.addView(big);
        page.addView(face, Ui.at(this, Ui.WRAP, Ui.WRAP, 0, 20, 0, 0));
        page.addView(Ui.text(this, "Madara", 34, Color.WHITE, true), Ui.at(this, Ui.WRAP, Ui.WRAP, 0, 22, 0, 0));
        TextView what = Ui.text(this, "Share screenshots, photos and files\nbetween this phone and your computer.", 16, Ui.SOFT, false);
        what.setGravity(Gravity.CENTER);
        page.addView(what, Ui.at(this, Ui.WRAP, Ui.WRAP, 0, 4, 0, 0));
        LinearLayout steps = Ui.column(this);
        steps.setBackground(Ui.round(this, Ui.CARD, 26));
        steps.setPadding(Ui.dp(this, 22), Ui.dp(this, 13), Ui.dp(this, 22), Ui.dp(this, 13));
        String[] all = {"Open Madara on your computer and go to its Phone page.", "Press \"Show code\".", "Scan it here."};
        for (int i = 0; i < all.length; i++) {
            LinearLayout step = new LinearLayout(this);
            step.addView(Ui.text(this, String.valueOf(i + 1), 15, Ui.SOFT, true), new LinearLayout.LayoutParams(Ui.dp(this, 28), Ui.WRAP));
            step.addView(Ui.text(this, all[i], 15, Color.WHITE, false), Ui.rest(this, 0, 0));
            steps.addView(step, Ui.at(this, Ui.FILL, Ui.WRAP, 0, 9, 0, 9));
        }
        page.addView(steps, Ui.at(this, Ui.FILL, Ui.WRAP, 0, 30, 0, 24));
        page.addView(new View(this), new LinearLayout.LayoutParams(1, 0, 1));
        page.addView(Ui.button(this, "Scan the code", v -> scan()), Ui.at(this, Ui.FILL, Ui.WRAP, 0, 0, 0, 6));
    }

    private void scan() {
        startActivityForResult(new Intent(this, ScanActivity.class), SCAN);
    }

    // ---- What's on top ----

    private void head(Eyes before) {
        LinearLayout head = Ui.row(this);
        if (before == null) before = new Eyes(this, 1);
        else ((FrameLayout) before.getParent()).removeView(before);
        eyes = before;
        eyes.awake(model.link == Model.Link.HERE);
        FrameLayout face = new FrameLayout(this);
        face.setBackground(Ui.round(this, Ui.LIGHTER, 30));
        face.setPadding(Ui.dp(this, 12), Ui.dp(this, 14), Ui.dp(this, 12), Ui.dp(this, 14));
        face.addView(eyes);
        head.addView(face);
        LinearLayout who = Ui.column(this);
        who.addView(Ui.line(this, model.pairing.name, 20, Color.WHITE, true));
        LinearLayout how = Ui.row(this);
        View dot = new View(this);
        dot.setBackground(Ui.round(this, model.link == Model.Link.HERE ? 0xFF30D158 : model.link == Model.Link.LOOKING ? 0xFFFFD60A : 0xFF8E8E93, 4));
        how.addView(dot, Ui.at(this, Ui.dp(this, 7), Ui.dp(this, 7), 0, 1, 7, 0));
        how.addView(Ui.text(this, model.link == Model.Link.HERE ? "Connected" : model.link == Model.Link.LOOKING ? "Looking for it…" : "Can't reach it", 14, Ui.SOFT, false));
        who.addView(how);
        head.addView(who, Ui.rest(this, 14, 10));
        ImageView more = Ui.icon(this, R.drawable.ic_more, Color.WHITE);
        more.setBackground(Ui.press(this, Ui.LIGHTER, 24));
        more.setContentDescription("More");
        more.setOnClickListener(v -> {
            PopupMenu menu = new PopupMenu(this, v, Gravity.END);
            item(menu, "Look again", model::retry);
            item(menu, "Scan another code", this::scan);
            item(menu, "Unlink", () -> new AlertDialog.Builder(this).setTitle("Unlink " + model.pairing.name + "?")
                    .setMessage("To link it again you scan its code again. What you saved stays.")
                    .setPositiveButton("Unlink", (d, w) -> model.unlink()).setNegativeButton("Cancel", null).show());
            menu.show();
        });
        head.addView(more, new LinearLayout.LayoutParams(Ui.dp(this, 48), Ui.dp(this, 48)));
        page.setGravity(Gravity.NO_GRAVITY);
        page.addView(head, Ui.at(this, Ui.FILL, Ui.WRAP, 0, 4, 0, 12));
    }

    private static void item(PopupMenu menu, String text, Runnable then) {
        menu.getMenu().add(text).setOnMenuItemClickListener(i -> {
            then.run();
            return true;
        });
    }

    private LinearLayout big(String text, int icon, View.OnClickListener then) {
        LinearLayout v = Ui.column(this);
        v.setBackground(Ui.press(this, Ui.CARD, 24));
        int in = Ui.dp(this, 18);
        v.setPadding(in, in, in, in);
        v.addView(Ui.icon(this, icon, Color.WHITE), new LinearLayout.LayoutParams(Ui.dp(this, 28), Ui.dp(this, 28)));
        v.addView(Ui.line(this, text, 15, Color.WHITE, true), Ui.at(this, Ui.WRAP, Ui.WRAP, 0, 12, 0, 0));
        v.setOnClickListener(then);
        v.setAccessibilityDelegate(Ui.asButton());
        return v;
    }

    // ---- The latest screenshot ----

    private static String[] rights() {
        if (Build.VERSION.SDK_INT >= 34) return new String[] {Manifest.permission.READ_MEDIA_IMAGES, Manifest.permission.READ_MEDIA_VISUAL_USER_SELECTED};
        return new String[] {Build.VERSION.SDK_INT >= 33 ? Manifest.permission.READ_MEDIA_IMAGES : Manifest.permission.READ_EXTERNAL_STORAGE};
    }

    private boolean allowed() {
        return checkSelfPermission(rights()[0]) == PackageManager.PERMISSION_GRANTED;
    }

    private void look() {
        if (!allowed() || isDestroyed()) return;
        painter.execute(() -> {
            Files.Screenshot now = Files.latest(this);
            main.post(() -> {
                if (now == null ? latest == null : latest != null && latest.uri.equals(now.uri)) return;
                latest = now;
                changed();
            });
        });
    }

    private void screenshot() {
        LinearLayout card = Ui.row(this);
        int in = Ui.dp(this, 16);
        card.setPadding(in, in, in, in);
        if (!allowed()) {
            card.setBackground(Ui.press(this, Ui.CARD, 24));
            card.addView(Ui.icon(this, R.drawable.ic_screenshot, Color.WHITE), new LinearLayout.LayoutParams(Ui.dp(this, 40), Ui.dp(this, 28)));
            LinearLayout text = Ui.column(this);
            text.addView(Ui.text(this, "Show my latest screenshot", 15, Color.WHITE, true));
            text.addView(Ui.text(this, "Then sending it is one tap. Needs access to all photos.", 13, Ui.SOFT, false));
            card.addView(text, Ui.rest(this, 14, 0));
            card.setOnClickListener(v -> {
                asked = true;
                requestPermissions(rights(), ALLOW);
            });
            card.setAccessibilityDelegate(Ui.asButton());
        } else if (latest != null) {
            Files.Screenshot shot = latest;
            card.setBackground(Ui.round(this, Ui.CARD, 26));
            ImageView small = picture(12);
            show(small, shot.uri.toString(), () -> getContentResolver().loadThumbnail(shot.uri, new Size(400, 800), null));
            card.addView(small, new LinearLayout.LayoutParams(Ui.dp(this, 62), Ui.dp(this, 108)));
            LinearLayout text = Ui.column(this);
            text.addView(Ui.text(this, "Latest screenshot", 17, Color.WHITE, true));
            long now = System.currentTimeMillis();
            CharSequence when = now - shot.at < DateUtils.MINUTE_IN_MILLIS ? "Just now" : DateUtils.getRelativeTimeSpanString(shot.at, now, DateUtils.MINUTE_IN_MILLIS);
            text.addView(Ui.text(this, when.toString(), 14, Ui.SOFT, false));
            TextView send = Ui.button(this, "Send", v -> send(Collections.singletonList(shot.uri)));
            send.setMinHeight(Ui.dp(this, 44));
            text.addView(send, Ui.at(this, Ui.WRAP, Ui.WRAP, 0, 12, 0, 0));
            card.addView(text, Ui.rest(this, 16, 0));
        } else {
            return;
        }
        page.addView(card);
    }

    @Override
    public void onRequestPermissionsResult(int code, String[] rights, int[] results) {
        super.onRequestPermissionsResult(code, rights, results);
        if (code != ALLOW) return;
        if (allowed()) {
            look();
            // Android's list of photos may hear of it a moment later.
            main.postDelayed(this::look, 1000);
            main.postDelayed(this::look, 4000);
        } else if (asked && !shouldShowRequestPermissionRationale(rights()[0])) {
            // Android doesn't ask again: it's in the settings then.
            startActivity(new Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", getPackageName(), null)));
        }
        asked = false;
        changed();
    }

    // ---- Sending ----

    private void pick(boolean onlyPhotos) {
        Intent pick;
        if (onlyPhotos && Build.VERSION.SDK_INT >= 33) {
            pick = new Intent(MediaStore.ACTION_PICK_IMAGES).putExtra(MediaStore.EXTRA_PICK_IMAGES_MAX, Math.min(30, MediaStore.getPickImagesMaxLimit()));
        } else {
            pick = new Intent(onlyPhotos ? Intent.ACTION_GET_CONTENT : Intent.ACTION_OPEN_DOCUMENT).setType("*/*").addCategory(Intent.CATEGORY_OPENABLE)
                    .putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true);
            if (onlyPhotos) pick.putExtra(Intent.EXTRA_MIME_TYPES, new String[] {"image/*", "video/*"});
        }
        try {
            startActivityForResult(pick, PICK);
        } catch (ActivityNotFoundException e) {
            trouble("This phone has no app to pick files with.");
        }
    }

    @Override
    protected void onActivityResult(int code, int result, Intent data) {
        super.onActivityResult(code, result, data);
        if (result != RESULT_OK || data == null) return;
        if (code == SCAN) {
            if (model.scanned(data.getStringExtra(ScanActivity.CODE))) scroll.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS);
            else otherCode();
        } else if (code == PICK) {
            List<Uri> all = new ArrayList<>();
            ClipData many = data.getClipData();
            for (int i = 0; many != null && i < many.getItemCount(); i++) all.add(many.getItemAt(i).getUri());
            if (all.isEmpty() && data.getData() != null) all.add(data.getData());
            send(all);
        }
    }

    /** Sends what was copied on this phone. */
    private View copied() {
        LinearLayout row = Ui.row(this);
        row.setBackground(Ui.press(this, Ui.CARD, 24));
        int in = Ui.dp(this, 18);
        row.setPadding(in, Ui.dp(this, 14), in, Ui.dp(this, 14));
        row.addView(Ui.icon(this, R.drawable.ic_paste, Color.WHITE), new LinearLayout.LayoutParams(Ui.dp(this, 28), Ui.dp(this, 28)));
        LinearLayout text = Ui.column(this);
        text.addView(Ui.text(this, "Send what you copied", 15, Color.WHITE, true));
        text.addView(Ui.text(this, "Links, text and pictures", 13, Ui.SOFT, false));
        row.addView(text, Ui.rest(this, 14, 0));
        row.setOnClickListener(v -> paste());
        row.setAccessibilityDelegate(Ui.asButton());
        return row;
    }

    private void paste() {
        ClipData clip = getSystemService(ClipboardManager.class).getPrimaryClip();
        List<Uri> files = new ArrayList<>();
        StringBuilder text = new StringBuilder();
        for (int i = 0; clip != null && i < clip.getItemCount(); i++) {
            ClipData.Item item = clip.getItemAt(i);
            Uri uri = item.getUri();
            if (uri != null && "content".equals(uri.getScheme())) files.add(uri);
            else if (item.getText() != null) text.append(text.length() > 0 ? "\n" : "").append(item.getText());
            else if (uri != null) text.append(text.length() > 0 ? "\n" : "").append(uri);
        }
        if (files.isEmpty() && text.toString().trim().isEmpty()) {
            Ui.tell(this, "Nothing copied", "Copy a link, some text or a picture first.");
            return;
        }
        model.send(files, text.toString());
        scroll.smoothScrollTo(0, 0);
    }

    private void send(List<Uri> all) {
        model.send(all, null);
        scroll.smoothScrollTo(0, 0);
    }

    private View sending(Model.Sending s) {
        LinearLayout row = Ui.row(this);
        row.setBackground(Ui.round(this, Ui.CARD, 22));
        int in = Ui.dp(this, 14);
        row.setPadding(in, in, Ui.dp(this, 4), in);
        Ring ring = new Ring(this);
        rings.put(s.id, ring);
        row.addView(ring, new LinearLayout.LayoutParams(Ui.dp(this, 34), Ui.dp(this, 34)));
        LinearLayout text = Ui.column(this);
        text.addView(Ui.line(this, "To " + model.pairing.name, 15, Color.WHITE, true));
        TextView part = Ui.text(this, "", 13, Ui.SOFT, false);
        parts.put(s.id, part);
        text.addView(part);
        row.addView(text, Ui.rest(this, 14, 0));
        row.addView(small(R.drawable.ic_close, "Stop sending", v -> s.stop()));
        return row;
    }

    private ImageView small(int icon, String what, View.OnClickListener then) {
        ImageView v = Ui.icon(this, icon, Color.WHITE);
        v.setBackground(Ui.press(this, 0, 24));
        v.setContentDescription(what);
        v.setOnClickListener(then);
        v.setLayoutParams(new LinearLayout.LayoutParams(Ui.dp(this, 48), Ui.dp(this, 48)));
        return v;
    }

    // ---- The shelf ----

    private void shelf(String title, boolean mine) {
        LinearLayout rows = null;
        for (Shared item : model.items) {
            if (item.mine != mine) continue;
            if (rows == null) {
                page.addView(Ui.text(this, title, 13, Ui.SOFT, true), Ui.at(this, Ui.WRAP, Ui.WRAP, 6, 22, 0, 8));
                rows = Ui.column(this);
                rows.setBackground(Ui.round(this, Ui.CARD, 24));
                rows.setClipToOutline(true);
                page.addView(rows);
            }
            rows.addView(row(item));
        }
    }

    private View row(Shared item) {
        LinearLayout row = Ui.row(this);
        row.setBackground(Ui.press(this, 0, 0));
        row.setPadding(Ui.dp(this, 14), Ui.dp(this, 9), Ui.dp(this, 4), Ui.dp(this, 9));
        ImageView thumb = picture(12);
        thumb.setBackgroundColor(0xFF2B2B2B);
        thumb.setImageResource(item.isLink() ? R.drawable.ic_link : item.text ? R.drawable.ic_text : symbol(item.name));
        thumb.setScaleType(ImageView.ScaleType.CENTER);
        boolean picture = !item.text && Files.isPicture(item.name);
        File file = picture ? model.file(item) : null;
        if (file != null) {
            show(thumb, item.id, () -> ImageDecoder.decodeBitmap(ImageDecoder.createSource(file), (d, info, source) -> {
                int least = Math.min(info.getSize().getWidth(), info.getSize().getHeight());
                d.setTargetSampleSize(Math.max(1, least / Ui.dp(this, 46)));
                d.setAllocator(ImageDecoder.ALLOCATOR_SOFTWARE);
            }));
        }
        row.addView(thumb, new LinearLayout.LayoutParams(Ui.dp(this, 46), Ui.dp(this, 46)));
        LinearLayout text = Ui.column(this);
        text.addView(Ui.line(this, item.name, 15, Color.WHITE, true));
        String size = Formatter.formatShortFileSize(this, item.size);
        String about = item.isLink() ? "Link · Tap to copy" : item.text ? "Text · Tap to copy" : model.isSaved(item) ? size + " · in Downloads" : size;
        text.addView(Ui.text(this, about, 13, Ui.SOFT, false));
        row.addView(text, Ui.rest(this, 14, 6));
        if (model.coming(item) >= 0) {
            Ring ring = new Ring(this);
            rings.put(item.id, ring);
            row.addView(ring, Ui.at(this, Ui.dp(this, 24), Ui.dp(this, 24), 12, 12, 12, 12));
        } else if (item.text) {
            row.addView(small(R.drawable.ic_copy, "Copy " + item.name, v -> copy(item)));
        } else if (model.isSaved(item)) {
            if (picture) row.addView(small(R.drawable.ic_copy, "Copy " + item.name, v -> copy(item)));
            row.addView(small(R.drawable.ic_share, "Share " + item.name, v -> share(item)));
        } else {
            row.addView(small(R.drawable.ic_download, "Save " + item.name, v -> model.save(item, u -> {})));
        }
        row.setOnClickListener(v -> {
            if (item.text) copy(item);
            else model.save(item, uri -> open(item, uri));
        });
        row.setOnLongClickListener(v -> {
            PopupMenu menu = new PopupMenu(this, text);
            if (item.text || picture) item(menu, "Copy", () -> copy(item));
            if (item.isLink()) item(menu, "Open link", () -> read(item, this::visit));
            item(menu, "Share", () -> share(item));
            item(menu, "Remove", () -> model.remove(item));
            menu.show();
            return true;
        });
        return row;
    }

    private void read(Shared item, Consumer<String> then) {
        model.fetch(item, file -> {
            try {
                then.accept(Files.read(file));
            } catch (IOException e) {
                trouble("It can't be read.");
            }
        });
    }

    /** Puts it on this phone's clipboard. */
    private void copy(Shared item) {
        if (item.text) read(item, text -> copy(ClipData.newPlainText("Madara", item.isLink() ? text.trim() : text)));
        else model.save(item, uri -> copy(ClipData.newUri(getContentResolver(), item.name, uri)));
    }

    private void copy(ClipData clip) {
        try {
            getSystemService(ClipboardManager.class).setPrimaryClip(clip);
            // Newer ones show it themselves.
            if (Build.VERSION.SDK_INT < 33) Toast.makeText(this, "Copied", Toast.LENGTH_SHORT).show();
        } catch (RuntimeException e) {
            trouble("It's too long to copy.");
        }
    }

    private void visit(String link) {
        try {
            startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(link.trim())));
        } catch (ActivityNotFoundException e) {
            trouble("No app on this phone opens links.");
        }
    }

    private static int symbol(String name) {
        String type = Files.type(name);
        if (type.startsWith("image/")) return R.drawable.ic_photos;
        if (type.startsWith("video/")) return R.drawable.ic_video;
        return type.startsWith("audio/") ? R.drawable.ic_music : R.drawable.ic_file;
    }

    private void open(Shared item, Uri uri) {
        if (isFinishing()) return;
        try {
            startActivity(new Intent(Intent.ACTION_VIEW).setDataAndType(uri, Files.type(item.name)).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION));
        } catch (ActivityNotFoundException | SecurityException e) {
            Ui.tell(this, "It's in Downloads", "No app on this phone opens \"" + item.name + "\". You find it in the folder Downloads › Madara.");
        }
    }

    private void share(Shared item) {
        if (item.text) {
            read(item, text -> startActivity(Intent.createChooser(new Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text), null)));
            return;
        }
        model.save(item, uri -> {
            if (isFinishing()) return;
            Intent send = new Intent(Intent.ACTION_SEND).setType(Files.type(item.name)).putExtra(Intent.EXTRA_STREAM, uri).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
            send.setClipData(ClipData.newRawUri(item.name, uri));
            startActivity(Intent.createChooser(send, null));
        });
    }

    // ---- Small pictures ----

    private interface Get {
        Bitmap get() throws IOException;
    }

    private ImageView picture(float radius) {
        ImageView v = new ImageView(this);
        v.setBackground(Ui.round(this, 0xFF2B2B2B, radius));
        v.setOutlineProvider(new android.view.ViewOutlineProvider() {
            @Override
            public void getOutline(View view, android.graphics.Outline outline) {
                outline.setRoundRect(0, 0, view.getWidth(), view.getHeight(), Ui.dp(MainActivity.this, radius));
            }
        });
        v.setClipToOutline(true);
        return v;
    }

    private void show(ImageView in, String key, Get get) {
        Consumer<Bitmap> put = b -> {
            in.setScaleType(ImageView.ScaleType.CENTER_CROP);
            in.setImageBitmap(b);
        };
        Bitmap known = pictures.get(key);
        if (known != null) {
            put.accept(known);
            return;
        }
        painter.execute(() -> {
            try {
                Bitmap b = get.get();
                main.post(() -> {
                    pictures.put(key, b);
                    put.accept(b);
                });
            } catch (IOException | RuntimeException ignored) {
                // Its kind is shown instead.
            }
        });
    }
}
