package dev.aratu.web;

import android.content.Context;
import android.graphics.Canvas;
import android.webkit.WebView;

import java.util.Arrays;
import java.util.function.Consumer;

/**
 * A web view that tells how far its page is scrolled, how large that is and how much is shown, in points. Between a
 * page and the next one it tells nothing, and that a page has finished comes after the size that it then has.
 */
final class MeasuredWebView extends WebView {
    private Consumer<float[]> onMeasured;
    private float[] sides;
    private boolean isHeld;
    private int page;

    MeasuredWebView(Context context) {
        super(context);
    }

    void follow(Consumer<float[]> onMeasured) {
        Runnable begin = () -> {
            this.onMeasured = onMeasured;
            invalidate();
        };
        if (getUrl() != null && getProgress() == 100) {
            onceLaidOut(begin);
        } else {
            begin.run();
        }
    }

    void hold() {
        isHeld = true;
        page++;
    }

    void measure() {
        isHeld = false;
        sides = null;
        invalidate();
    }

    void finish(Runnable tell) {
        if (onMeasured == null) {
            tell.run();
            return;
        }
        int finished = page;
        onceLaidOut(() -> {
            if (page == finished) {
                tellIfNew(measured());
                tell.run();
            }
        });
    }

    private void onceLaidOut(Runnable then) {
        postVisualStateCallback(0, new VisualStateCallback() {
            @Override
            public void onComplete(long request) {
                then.run();
            }
        });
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
