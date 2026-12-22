package dev.aratu;

import android.view.Choreographer;
import android.view.View;
import android.widget.Magnifier;

/** The magnifier over a point of the window. */
final class Loupe {
    private final View window;
    private final Choreographer.FrameCallback refresh = this::refresh;
    private Magnifier magnifier;

    Loupe(View window) {
        this.window = window;
    }

    void show(float x, float y) {
        if (magnifier == null) {
            magnifier = new Magnifier.Builder(window).build();
            Choreographer.getInstance().postFrameCallback(refresh);
        }
        magnifier.show(x, y);
    }

    // It copies the window, which only shows the new position a frame or two later.
    private void refresh(long time) {
        magnifier.update();
        Choreographer.getInstance().postFrameCallback(refresh);
    }

    void hide() {
        if (magnifier != null) {
            Choreographer.getInstance().removeFrameCallback(refresh);
            magnifier.dismiss();
            magnifier = null;
        }
    }
}
