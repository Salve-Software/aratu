package dev.aratu.web;

import android.content.Context;
import android.graphics.Canvas;
import android.webkit.WebView;

import java.util.Arrays;
import java.util.function.Consumer;

/**
 * A web view that tells how far its page is scrolled, how large that is and how much is shown, in points. Between a
 * page and the next one it tells nothing.
 */
final class MeasuredWebView extends WebView {
    private Consumer<float[]> onMeasured;
    private float[] sides;
    private boolean isHeld;

    MeasuredWebView(Context context) {
        super(context);
    }

    void follow(Consumer<float[]> onMeasured) {
        this.onMeasured = onMeasured;
        invalidate();
    }

    void hold() {
        isHeld = true;
    }

    void measure() {
        isHeld = false;
        sides = null;
        invalidate();
    }

    @Override
    protected void onDraw(Canvas canvas) {
        super.onDraw(canvas);
        if (onMeasured != null && !isHeld) {
            tellIfNew(measured());
        }
    }

    private void tellIfNew(float[] now) {
        if (!Arrays.equals(sides, now)) {
            sides = now;
            onMeasured.accept(now);
        }
    }

    private float[] measured() {
        float density = getResources().getDisplayMetrics().density;
        return new float[] {
            getScrollX() / density, getScrollY() / density,
            computeHorizontalScrollRange() / density, computeVerticalScrollRange() / density,
            getWidth() / density, getHeight() / density,
        };
    }
}
