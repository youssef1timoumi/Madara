package com.youssef1timoumi.madara;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.Path;
import android.os.SystemClock;
import android.view.View;

/** Madara's face: awake while the computer is there, and asleep while it isn't. */
final class Eyes extends View {
    private final float size;
    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Path path = new Path();
    private boolean awake;
    private float side, aim;
    private long blink, next;

    Eyes(Context c, float size) {
        super(c);
        this.size = size * getResources().getDisplayMetrics().density;
        setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_NO);
        paint.setStrokeCap(Paint.Cap.ROUND);
        paint.setColor(Color.WHITE);
    }

    void awake(boolean now) {
        if (awake == now) return;
        awake = now;
        invalidate();
    }

    @Override
    protected void onMeasure(int w, int h) {
        setMeasuredDimension(Math.round(40 * size), Math.round(14 * size));
    }

    @Override
    protected void onDraw(Canvas canvas) {
        long now = SystemClock.uptimeMillis();
        float cx = getWidth() / 2f, cy = getHeight() / 2f, apart = 7.5f * size;
        if (!awake) {
            paint.setStyle(Paint.Style.STROKE);
            paint.setStrokeWidth(1.9f * size);
            paint.setAlpha(205);
            for (int s = -1; s < 2; s += 2) {
                float x = cx + s * apart;
                path.rewind();
                path.moveTo(x - 4.5f * size, cy - size);
                path.quadTo(x, cy + 4 * size, x + 4.5f * size, cy - size);
                canvas.drawPath(path, paint);
            }
            return;
        }
        if (now >= next) {
            if (next > 0) {
                blink = now;
                aim = new float[] {0, 0, -4, 4}[(int) (Math.random() * 4)] * size;
            }
            next = now + 2500 + (long) (Math.random() * 2500);
        }
        float shut = Math.max(0, 1 - Math.abs(now - blink - 100) / 100f);
        boolean moves = now - blink < 260 || Math.abs(aim - side) > 0.3f;
        side += (aim - side) * 0.16f;
        float high = (11 - 9.4f * shut) * size / 2, wide = 3 * size;
        paint.setStyle(Paint.Style.FILL);
        paint.setAlpha(255);
        for (int s = -1; s < 2; s += 2) {
            float x = cx + s * apart + side;
            canvas.drawRoundRect(x - wide, cy - high, x + wide, cy + high, wide, wide, paint);
        }
        // Still between blinks, to let the phone rest.
        if (moves) postInvalidateOnAnimation(); else postInvalidateDelayed(Math.max(16, next - now));
    }
}
