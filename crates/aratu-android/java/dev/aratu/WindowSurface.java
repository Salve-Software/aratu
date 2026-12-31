package dev.aratu;

import android.os.Handler;
import android.view.Surface;
import android.view.SurfaceHolder;
import android.view.Window;

/** Gives native code the surface of the window, and tells the system when it was drawn. */
final class WindowSurface implements SurfaceHolder.Callback2 {
    private static final long FRAME_TIMEOUT_MILLIS = 2000;

    private final Native app;
    private final Window window;
    private final Handler asyncHandler;
    private final Runnable giveUp = this::reportDrawn;
    private Runnable onDrawn;
    private SurfaceParent parent;

    WindowSurface(Native app, Window window, Handler asyncHandler) {
        this.app = app;
        this.window = window;
        this.asyncHandler = asyncHandler;
    }

    @Override
    public void surfaceCreated(SurfaceHolder holder) {
        if (SurfaceParent.isNeeded()) {
            parent = new SurfaceParent();
        }
        app.surfaceCreated(holder.getSurface(), parentOfSurfaces());
    }

    @Override
    public void surfaceChanged(SurfaceHolder holder, int format, int width, int height) {
        app.surfaceChanged(holder.getSurface(), parentOfSurfaces());
    }

    private Surface parentOfSurfaces() {
        if (parent == null) {
            return null;
        }
        parent.putInto(window.getDecorView());
        return parent.surface;
    }

    @Override
    public void surfaceDestroyed(SurfaceHolder holder) {
        app.surfaceDestroyed();
        if (parent != null) {
            parent.release();
            parent = null;
        }
        reportDrawn();
    }

    // Until the answer the system shows what it did before, as the splash screen.
    @Override
    public void surfaceRedrawNeededAsync(SurfaceHolder holder, Runnable drawn) {
        reportDrawn();
        onDrawn = drawn;
        asyncHandler.postDelayed(giveUp, FRAME_TIMEOUT_MILLIS);
        app.surfaceRedrawNeeded();
    }

    @Override
    public void surfaceRedrawNeeded(SurfaceHolder holder) {}

    void reportDrawn() {
        asyncHandler.removeCallbacks(giveUp);
        Runnable drawn = onDrawn;
        onDrawn = null;
        if (drawn != null) {
            drawn.run();
        }
    }
}
