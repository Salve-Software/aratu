package dev.aratu;

import android.os.Handler;
import android.view.SurfaceHolder;

/** Gives native code the surface of the window, and tells the system when it was drawn. */
final class WindowSurface implements SurfaceHolder.Callback2 {
    private static final long FRAME_TIMEOUT_MILLIS = 2000;

    private final Native app;
    private final Handler asyncHandler;
    private final Runnable giveUp = this::reportDrawn;
    private Runnable onDrawn;

    WindowSurface(Native app, Handler asyncHandler) {
        this.app = app;
        this.asyncHandler = asyncHandler;
    }

    @Override
    public void surfaceCreated(SurfaceHolder holder) {
        app.surfaceCreated(holder.getSurface());
    }

    @Override
    public void surfaceChanged(SurfaceHolder holder, int format, int width, int height) {
        app.surfaceChanged(holder.getSurface());
    }

    @Override
    public void surfaceDestroyed(SurfaceHolder holder) {
        app.surfaceDestroyed();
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
