package dev.aratu;

import android.graphics.Insets;
import android.graphics.PixelFormat;
import android.graphics.Point;
import android.graphics.Rect;
import android.view.MotionEvent;
import android.view.SurfaceControl;
import android.view.SurfaceControlViewHost;
import android.view.SurfaceHolder;
import android.view.View;
import android.view.WindowInsets;
import android.widget.FrameLayout;

/** A view of the app's under the window, in a surface of its own that goes with the frames. */
final class NativeViewHost implements SurfaceHolder.Callback {
    /** How long after the last frame that moved a native view it is at rest, in milliseconds. */
    private static final long REST = 150;
    /** What of the window's edges a native view is told of. */
    private static final int[] EDGES = {
        WindowInsets.Type.statusBars(),
        WindowInsets.Type.navigationBars(),
        WindowInsets.Type.displayCutout(),
        WindowInsets.Type.ime(),
    };

    final NativeViewRoot root;
    final NativeViewSurface stand;
    private final NativeViews views;
    private final long serial;
    private final Runnable settle = this::settle;
    private SurfaceControlViewHost host;
    private boolean closed;
    // What the last frame told, by the thread that draws.
    private final Rect part = new Rect();
    private final Rect place = new Rect();
    private int width;
    private int height;

    NativeViewHost(NativeViews views, long serial, View view) {
        this.views = views;
        this.serial = serial;
        root = new NativeViewRoot(views.activity, this, view);
        stand = new NativeViewSurface(views.activity, this);
        stand.getHolder().setFormat(PixelFormat.TRANSLUCENT);
        stand.getHolder().addCallback(this);
        views.room.addView(stand, new FrameLayout.LayoutParams(1, 1));
    }

    synchronized void take(int[] facts, int at, SurfaceControl.Transaction moves) {
        boolean resized = width != facts[at + 1] || height != facts[at + 2];
        width = facts[at + 1];
        height = facts[at + 2];
        part.set(facts[at + 3], facts[at + 4], facts[at + 5], facts[at + 6]);
        place.set(facts[at + 7], facts[at + 8], facts[at + 9], facts[at + 10]);
        move(moves);
        if (resized) {
            views.ahead.post(this::resize);
        }
        views.ahead.removeCallbacks(settle);
        views.ahead.postDelayed(settle, REST);
    }

    /** Where in the window its corner is, which may be out of what shows of it. */
    synchronized Point corner() {
        return new Point(place.left - part.left, place.top - part.top);
    }

    private boolean shows() {
        return !part.isEmpty() && !place.isEmpty();
    }

    private void move(SurfaceControl.Transaction moves) {
        SurfaceControl surface = stand.getSurfaceControl();
        if (surface != null && surface.isValid()) {
            moves.setVisibility(surface, shows());
            if (shows()) {
                moves.setGeometry(surface, part, place, 0);
            }
        }
    }

    /** The system puts the surface where the view it hangs from is: back to its place. */
    private synchronized void moveBack() {
        SurfaceControl.Transaction moves = new SurfaceControl.Transaction();
        move(moves);
        moves.apply();
    }

    /**
     * Lays the view the surface hangs from out where that is, for who asks the system where
     * the native view is: to services it tells that as the view is laid out, and not as it is moved.
     */
    private void settle() {
        synchronized (this) {
            FrameLayout.LayoutParams at = new FrameLayout.LayoutParams(
                    Math.max(width, 1), Math.max(height, 1));
            at.leftMargin = corner().x;
            at.topMargin = corner().y;
            stand.setLayoutParams(at);
            stand.setImportantForAccessibility(shows()
                    ? View.IMPORTANT_FOR_ACCESSIBILITY_AUTO
                    : View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS);
        }
        stand.post(this::moveBack);
        stand.tellEdges();
    }

    /** What covers the native view of what covers the edges of the window. */
    synchronized WindowInsets covered(WindowInsets window) {
        WindowInsets.Builder own = new WindowInsets.Builder();
        int left = corner().x;
        int top = corner().y;
        for (int edge : EDGES) {
            Insets all = window.getInsets(edge);
            own.setInsets(edge, Insets.of(
                    Math.max(0, all.left - left),
                    Math.max(0, all.top - top),
                    Math.max(0, left + width - views.room.getWidth() + all.right),
                    Math.max(0, top + height - views.room.getHeight() + all.bottom)));
            own.setVisible(edge, window.isVisible(edge));
        }
        return own.build();
    }

    private void resize() {
        settle();
        if (host != null) {
            host.relayout(stand.getLayoutParams().width, stand.getLayoutParams().height);
        }
    }

    @Override
    public void surfaceCreated(SurfaceHolder holder) {
        if (closed) {
            return;
        }
        if (host == null) {
            host = new SurfaceControlViewHost(
                    views.activity, views.activity.getDisplay(), stand.getHostToken());
            host.setView(root, Math.max(width, 1), Math.max(height, 1));
            root.getViewTreeObserver().registerFrameCommitCallback(
                    () -> Native.nativeViewDrawn(serial));
        }
        stand.setChildSurfacePackage(host.getSurfacePackage());
        moveBack();
    }

    @Override
    public void surfaceChanged(SurfaceHolder holder, int format, int width, int height) {
        moveBack();
    }

    @Override
    public void surfaceDestroyed(SurfaceHolder holder) {}

    /** Takes what a finger does, told in pixels of the window. */
    void touch(long began, long now, int action, int[] ids, float[] told, int device,
            int source) {
        if (closed || host == null) {
            return;
        }
        boolean leaves = action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_CANCEL;
        views.touches(this, leaves);
        if (action == MotionEvent.ACTION_DOWN && views.activity.hasWindowFocus()) {
            stand.handOver();
        } else if (action == MotionEvent.ACTION_DOWN) {
            root.waitFor(NativeViewRoot.LOSS);
        }
        MotionEvent.PointerProperties[] fingers = new MotionEvent.PointerProperties[ids.length];
        MotionEvent.PointerCoords[] places = new MotionEvent.PointerCoords[ids.length];
        for (int at = 0; at < ids.length; at++) {
            fingers[at] = new MotionEvent.PointerProperties();
            fingers[at].id = ids[at];
            fingers[at].toolType = MotionEvent.TOOL_TYPE_FINGER;
            places[at] = inside(told[4 * at], told[4 * at + 1]);
            places[at].pressure = told[4 * at + 2];
            places[at].size = told[4 * at + 3];
        }
        MotionEvent event = MotionEvent.obtain(began, now, action, ids.length, fingers, places,
                0, 0, 1, 1, device, 0, source, 0);
        root.dispatchTouchEvent(event);
        event.recycle();
    }

    /** Where a point of the window is in the native view. */
    private synchronized MotionEvent.PointerCoords inside(float x, float y) {
        MotionEvent.PointerCoords at = new MotionEvent.PointerCoords();
        at.x = part.left + (x - place.left) * part.width() / Math.max(place.width(), 1);
        at.y = part.top + (y - place.top) * part.height() / Math.max(place.height(), 1);
        return at;
    }

    void close() {
        closed = true;
        views.ahead.removeCallbacks(settle);
        views.forget(this);
        views.room.removeView(stand);
        if (host != null) {
            host.release();
            host = null;
        }
    }
}
