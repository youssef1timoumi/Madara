package com.youssef1timoumi.madara;

import android.app.Activity;
import android.content.Intent;
import android.graphics.Color;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.Parcelable;
import android.view.Gravity;
import android.view.WindowManager;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.TextView;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

/** What Madara shows when it's picked in another app's share menu: how the files get there. */
public final class ShareActivity extends Activity implements Model.Watcher {
    /** Stays when the phone is turned around. */
    private static List<Model.Sending> going = Collections.emptyList();

    private Model model;
    private TextView title, about, button;
    private Ring ring;
    private Eyes eyes;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        model = Model.of(this);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        getWindow().setLayout(Ui.FILL, Ui.FILL);
        FrameLayout all = new FrameLayout(this);
        Ui.inside(all, 16);
        LinearLayout card = Ui.column(this);
        card.setBackground(Ui.round(this, Ui.CARD, 30));
        int in = Ui.dp(this, 20);
        card.setPadding(in, in, in, in);
        LinearLayout row = Ui.row(this);
        FrameLayout face = new FrameLayout(this);
        face.setBackground(Ui.round(this, 0xFF262626, 30));
        face.setPadding(Ui.dp(this, 12), Ui.dp(this, 14), Ui.dp(this, 12), Ui.dp(this, 14));
        eyes = new Eyes(this, 1);
        face.addView(eyes);
        row.addView(face);
        LinearLayout text = Ui.column(this);
        title = Ui.line(this, "", 17, Color.WHITE, true);
        about = Ui.text(this, "", 14, Ui.SOFT, false);
        text.addView(title);
        text.addView(about);
        row.addView(text, Ui.rest(this, 14, 10));
        ring = new Ring(this);
        row.addView(ring, new LinearLayout.LayoutParams(Ui.dp(this, 34), Ui.dp(this, 34)));
        card.addView(row);
        button = Ui.button(this, "", v -> finish());
        card.addView(button, Ui.at(this, Ui.FILL, Ui.WRAP, 0, 18, 0, 0));
        FrameLayout.LayoutParams low = new FrameLayout.LayoutParams(Ui.FILL, Ui.WRAP, Gravity.BOTTOM);
        all.addView(card, low);
        setContentView(all);
        setFinishOnTouchOutside(false);
        if (state == null) going = model.send(uris(getIntent()), getIntent().getStringExtra(Intent.EXTRA_TEXT));
    }

    @SuppressWarnings("deprecation")
    private static List<Uri> uris(Intent intent) {
        List<Uri> all = new ArrayList<>();
        if (Intent.ACTION_SEND_MULTIPLE.equals(intent.getAction())) {
            List<Parcelable> many = intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM);
            for (Parcelable p : many == null ? Collections.<Parcelable>emptyList() : many) if (p instanceof Uri) all.add((Uri) p);
        } else {
            Parcelable p = intent.getParcelableExtra(Intent.EXTRA_STREAM);
            if (p instanceof Uri) all.add((Uri) p);
        }
        return all;
    }

    @Override
    protected void onStart() {
        super.onStart();
        model.watch(this);
        changed();
    }

    @Override
    protected void onStop() {
        super.onStop();
        model.unwatch(this);
    }

    @Override
    public void trouble(String text) {
        // It's in the card.
    }

    @Override
    public void moved() {
        changed();
    }

    @Override
    public void changed() {
        if (model.pairing == null) {
            say("No computer yet", "Link your computer first, then share this again.", "Open Madara");
            button.setOnClickListener(v -> {
                startActivity(new Intent(this, MainActivity.class));
                finish();
            });
            return;
        }
        int left = 0;
        double part = 0;
        String trouble = null;
        for (Model.Sending s : going) {
            if (s.trouble != null) trouble = s.trouble;
            if (!s.done && s.trouble == null && !s.isStopped()) left++;
            part += s.done ? 1 : s.part;
        }
        int n = going.size();
        boolean text = n == 1 && going.get(0).text;
        String files = text ? "Text" : n == 1 ? "1 file" : n + " files";
        if (n == 0) {
            say("Nothing to send", "That app gave no file to Madara.", "Close");
        } else if (left > 0) {
            say("To " + model.pairing.name, "Sending " + (text ? "text" : files) + "…", "Stop");
            ring.setVisibility(android.view.View.VISIBLE);
            ring.part(part / n);
            button.setOnClickListener(v -> {
                going.forEach(Job::stop);
                finish();
            });
        } else if (trouble != null) {
            say("That didn't work", trouble, "Close");
        } else {
            say("Sent", files + " to " + model.pairing.name, "Done");
            eyes.awake(true);
            // Long enough to be read.
            new Handler(Looper.getMainLooper()).postDelayed(this::finish, 1600);
        }
    }

    private void say(String what, String more, String press) {
        title.setText(what);
        about.setText(more);
        button.setText(press);
        button.setOnClickListener(v -> finish());
        ring.setVisibility(android.view.View.GONE);
        eyes.awake(model.pairing != null);
    }

    @Override
    public void finish() {
        super.finish();
        if (Build.VERSION.SDK_INT >= 34) overrideActivityTransition(OVERRIDE_TRANSITION_CLOSE, 0, android.R.anim.fade_out);
    }
}
