package dev.aratu;

import android.view.Choreographer;
import android.view.View;
import android.widget.Magnifier;

/** What is around a point of the window, larger and above it. */
final class Loupe {
    private final View window;
    private final Choreographer.FrameCallback refresh = this::refresh;
    private Magnifier shown;

    Loupe(View window) {
        this.window = window;
    }

    void show(float x, float y) {
        if (shown == null) {
            shown = new Magnifier.Builder(window).build();
            Choreographer.getInstance().postFrameCallback(refresh);
        }
        shown.show(x, y);
    }

    /** It copies what the window shows, which comes a frame or two after it is moved. */
    private void refresh(long time) {
        shown.update();
        Choreographer.getInstance().postFrameCallback(refresh);
    }

    void hide() {
        if (shown != null) {
            Choreographer.getInstance().removeFrameCallback(refresh);
            shown.dismiss();
            shown = null;
        }
    }
}
