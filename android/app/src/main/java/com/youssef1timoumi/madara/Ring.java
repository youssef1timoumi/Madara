package com.youssef1timoumi.madara;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.view.View;

/** How much of a file is done. */
final class Ring extends View {
    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final float wide;
    private double part;

    Ring(Context c) {
        super(c);
        wide = 3.5f * getResources().getDisplayMetrics().density;
        paint.setStyle(Paint.Style.STROKE);
        paint.setStrokeWidth(wide);
        paint.setStrokeCap(Paint.Cap.ROUND);
    }

    void part(double now) {
        part = now;
        setContentDescription(Math.round(now * 100) + "%");
        invalidate();
    }

    @Override
    protected void onDraw(Canvas canvas) {
        float in = wide / 2 + 1, w = getWidth() - in, h = getHeight() - in;
        paint.setColor(0x26FFFFFF);
        canvas.drawOval(in, in, w, h, paint);
        paint.setColor(Color.WHITE);
        canvas.drawArc(in, in, w, h, -90, (float) (360 * Math.max(part, 0.03)), false, paint);
    }
}
