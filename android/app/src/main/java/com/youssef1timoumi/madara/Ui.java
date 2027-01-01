package com.youssef1timoumi.madara;

import android.app.Activity;
import android.content.Context;
import android.content.res.ColorStateList;
import android.graphics.Color;
import android.graphics.Insets;
import android.graphics.Typeface;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.RippleDrawable;
import android.os.Build;
import android.text.TextUtils;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowInsets;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.TextView;

/** The looks that all screens share. */
final class Ui {
    static final int CARD = 0xFF171717, LIGHTER = 0xFF1C1C1C, SOFT = 0x99FFFFFF;
    static final int FILL = ViewGroup.LayoutParams.MATCH_PARENT, WRAP = ViewGroup.LayoutParams.WRAP_CONTENT;

    private Ui() {}

    static int dp(Context c, float n) {
        return Math.round(n * c.getResources().getDisplayMetrics().density);
    }

    static Drawable round(Context c, int color, float radius) {
        GradientDrawable d = new GradientDrawable();
        d.setColor(color);
        d.setCornerRadius(dp(c, radius));
        return d;
    }

    /** A background that shows where it's pressed. */
    static Drawable press(Context c, int color, float radius) {
        boolean light = Color.luminance(color) > 0.5 && Color.alpha(color) > 128;
        return new RippleDrawable(ColorStateList.valueOf(light ? 0x33000000 : 0x2EFFFFFF), color == 0 ? null : round(c, color, radius), round(c, Color.WHITE, radius));
    }

    static TextView text(Context c, String text, float size, int color, boolean bold) {
        TextView v = new TextView(c);
        v.setText(text);
        v.setTextSize(size);
        v.setTextColor(color);
        if (bold) v.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        return v;
    }

    static TextView line(Context c, String text, float size, int color, boolean bold) {
        TextView v = text(c, text, size, color, bold);
        v.setSingleLine(true);
        v.setEllipsize(TextUtils.TruncateAt.MIDDLE);
        return v;
    }

    static ImageView icon(Context c, int which, int color) {
        ImageView v = new ImageView(c);
        v.setImageResource(which);
        v.setImageTintList(ColorStateList.valueOf(color));
        v.setScaleType(ImageView.ScaleType.CENTER_INSIDE);
        return v;
    }

    /** The one thing to do on a screen. */
    static TextView button(Context c, String text, View.OnClickListener then) {
        TextView v = text(c, text, 16, Color.BLACK, true);
        v.setGravity(Gravity.CENTER);
        v.setBackground(press(c, Color.WHITE, 27));
        v.setMinHeight(dp(c, 54));
        v.setPadding(dp(c, 22), 0, dp(c, 22), 0);
        v.setOnClickListener(then);
        v.setAccessibilityDelegate(asButton());
        return v;
    }

    static View.AccessibilityDelegate asButton() {
        return new View.AccessibilityDelegate() {
            @Override
            public void onInitializeAccessibilityNodeInfo(View host, android.view.accessibility.AccessibilityNodeInfo info) {
                super.onInitializeAccessibilityNodeInfo(host, info);
                info.setClassName("android.widget.Button");
            }
        };
    }

    static LinearLayout row(Context c) {
        LinearLayout v = new LinearLayout(c);
        v.setGravity(Gravity.CENTER_VERTICAL);
        return v;
    }

    static LinearLayout column(Context c) {
        LinearLayout v = new LinearLayout(c);
        v.setOrientation(LinearLayout.VERTICAL);
        return v;
    }

    static LinearLayout.LayoutParams at(Context c, int w, int h, float left, float top, float right, float bottom) {
        LinearLayout.LayoutParams p = new LinearLayout.LayoutParams(w, h);
        p.setMargins(dp(c, left), dp(c, top), dp(c, right), dp(c, bottom));
        return p;
    }

    /** Takes all the room that's left. */
    static LinearLayout.LayoutParams rest(Context c, float left, float right) {
        LinearLayout.LayoutParams p = at(c, 0, WRAP, left, 0, right, 0);
        p.weight = 1;
        return p;
    }

    /** Keeps what's in a view off the status bar and the buttons at the bottom. */
    static void inside(View v, float all) {
        int edge = dp(v.getContext(), all);
        v.setPadding(edge, edge, edge, edge);
        v.setOnApplyWindowInsetsListener((view, insets) -> {
            int l, t, r, b;
            if (Build.VERSION.SDK_INT >= 30) {
                Insets in = insets.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
                l = in.left;
                t = in.top;
                r = in.right;
                b = in.bottom;
            } else {
                l = insets.getSystemWindowInsetLeft();
                t = insets.getSystemWindowInsetTop();
                r = insets.getSystemWindowInsetRight();
                b = insets.getSystemWindowInsetBottom();
            }
            view.setPadding(edge + l, edge + t, edge + r, edge + b);
            return insets;
        });
    }

    static void tell(Activity on, String title, String text) {
        if (on.isFinishing() || on.isDestroyed()) return;
        new android.app.AlertDialog.Builder(on).setTitle(title).setMessage(text).setPositiveButton("OK", null).show();
    }
}
