package dev.aratu;

import android.graphics.Insets;
import android.graphics.Matrix;
import android.graphics.PixelFormat;
import android.graphics.Point;
import android.graphics.Rect;
import android.graphics.RectF;
import android.view.Gravity;
import android.view.MotionEvent;
import android.view.SurfaceControl;
import android.view.SurfaceControlViewHost;
import android.view.SurfaceHolder;
import android.view.View;
import android.view.WindowInsets;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.widget.FrameLayout;

/** One native view, in a surface of its own that native code moves with its frames. */
final class NativeViewHost implements SurfaceHolder.Callback {
    private static final long LAYOUT_DELAY_MILLIS = 150;
    private static final int[] INSET_TYPES = {
        WindowInsets.Type.statusBars(),
        WindowInsets.Type.navigationBars(),
        WindowInsets.Type.displayCutout(),
        WindowInsets.Type.ime(),
    };

    final NativeViewRoot root;
    final NativeViewSurface surfaceView;
    final View standIn;
    private final NativeViews views;
    private final int number;
    private final long serial;
    private final Runnable updateLayout = this::updateLayout;
    private SurfaceControlViewHost viewHost;
    private boolean hasSurface;
    private boolean closed;
    private final Rect sourceCrop = new Rect();
    private final Rect destFrame = new Rect();
    private final int[] windowOnScreen = new int[2];
    private int width;
    private int height;
    private int appDrags;
    private int colorUnder;

    NativeViewHost(NativeViews views, int number, long serial, View view) {
        this.views = views;
        this.number = number;
        this.serial = serial;
        root = new NativeViewRoot(views.activity, this, view);
        surfaceView = new NativeViewSurface(views.activity, this);
        standIn = KeyboardOfView.IS_NEEDED ? new KeyboardOfView(this) : surfaceView;
        root.getViewTreeObserver().addOnGlobalFocusChangeListener((before, now) -> tellField());
        surfaceView.getHolder().setFormat(PixelFormat.TRANSLUCENT);
        surfaceView.getHolder().addCallback(this);
        views.container.addView(standIn, new FrameLayout.LayoutParams(1, 1));
    }

    synchronized void place(int[] placements, int at, SurfaceControl.Transaction transaction) {
        boolean resized = width != placements[at + 1] || height != placements[at + 2];
        width = placements[at + 1];
        height = placements[at + 2];
        sourceCrop.set(placements[at + 3], placements[at + 4], placements[at + 5],
                placements[at + 6]);
        destFrame.set(placements[at + 7], placements[at + 8], placements[at + 9],
                placements[at + 10]);
        applyGeometry(transaction);
        views.popups.follow(this);
        if (resized) {
            views.asyncHandler.post(this::resize);
        }
        views.asyncHandler.removeCallbacks(updateLayout);
        views.asyncHandler.postDelayed(updateLayout, LAYOUT_DELAY_MILLIS);
    }

    synchronized Point positionInWindow() {
        return new Point(destFrame.left - sourceCrop.left, destFrame.top - sourceCrop.top);
    }

    Rect visibleWindowFrame() {
        return views.popups.visibleFrameFrom(this);
    }

    private boolean isVisible() {
        return !sourceCrop.isEmpty() && !destFrame.isEmpty();
    }

    private void applyGeometry(SurfaceControl.Transaction transaction) {
        SurfaceControl surface = surfaceView.getSurfaceControl();
        if (surface != null && surface.isValid()) {
            transaction.setVisibility(surface, isVisible());
            if (isVisible()) {
                transaction.setGeometry(surface, sourceCrop, destFrame, 0);
            }
        }
    }

    private synchronized void restoreGeometry() {
        SurfaceControl.Transaction transaction = new SurfaceControl.Transaction();
        applyGeometry(transaction);
        transaction.apply();
    }

    // The system reads the position of the view from its layout, and moves the surface back there.
    private void updateLayout() {
        synchronized (this) {
            FrameLayout.LayoutParams layout = new FrameLayout.LayoutParams(
                    Math.max(width, 1), Math.max(height, 1));
            layout.gravity = Gravity.TOP | Gravity.LEFT;
            layout.leftMargin = positionInWindow().x;
            layout.topMargin = positionInWindow().y;
            standIn.setLayoutParams(layout);
            surfaceView.setImportantForAccessibility(isVisible()
                    ? View.IMPORTANT_FOR_ACCESSIBILITY_AUTO
                    : View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS);
        }
        surfaceView.post(this::restoreGeometry);
        surfaceView.forwardInsets();
    }

    private void resize() {
        updateLayout();
        if (viewHost != null) {
            FrameLayout.LayoutParams layout =
                    (FrameLayout.LayoutParams) standIn.getLayoutParams();
            viewHost.relayout(layout.width, layout.height);
        } else if (hasSurface) {
            show();
        }
    }

    synchronized WindowInsets insetsFrom(WindowInsets window) {
        WindowInsets.Builder own = new WindowInsets.Builder();
        Point position = positionInWindow();
        int rightGap = views.container.getWidth() - position.x - width;
        int bottomGap = views.container.getHeight() - position.y - height;
        for (int type : INSET_TYPES) {
            Insets insets = window.getInsets(type);
            own.setInsets(type, Insets.of(
                    Math.max(0, insets.left - position.x),
                    Math.max(0, insets.top - position.y),
                    Math.max(0, insets.right - rightGap),
                    Math.max(0, insets.bottom - bottomGap)));
            own.setVisible(type, window.isVisible(type));
        }
        return own.build();
    }

    @Override
    public void surfaceCreated(SurfaceHolder holder) {
        hasSurface = true;
        show();
    }

    private synchronized boolean hasSize() {
        return width > 0 && height > 0;
    }

    // A web page keeps the zoom of its first size, so the view waits until that is known.
    private void show() {
        if (closed || !hasSize()) {
            return;
        }
        if (viewHost == null) {
            viewHost = new SurfaceControlViewHost(
                    views.activity, views.activity.getDisplay(), surfaceView.getHostToken());
            viewHost.setView(root, width, height);
            root.getViewTreeObserver().registerFrameCommitCallback(
                    () -> views.app.nativeViewDrawn(serial));
        }
        surfaceView.setChildSurfacePackage(viewHost.getSurfacePackage());
        restoreGeometry();
    }

    @Override
    public void surfaceChanged(SurfaceHolder holder, int format, int width, int height) {
        restoreGeometry();
    }

    @Override
    public void surfaceDestroyed(SurfaceHolder holder) {
        hasSurface = false;
    }

    void touch(long downTime, long eventTime, int action, int[] pointerIds, float[] pointerCoords,
            int device, int source) {
        if (closed || viewHost == null) {
            return;
        }
        boolean isLast = action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_CANCEL;
        views.onTouched(this, isLast);
        if (action == MotionEvent.ACTION_DOWN) {
            if (surfaceView.isFocused() && views.activity.hasWindowFocus()) {
                surfaceView.takeFocus();
            } else if (surfaceView.isFocused() || root.hasWindowFocus()) {
                root.holdTouches(NativeViewRoot.FOCUS_LOSS_MILLIS);
            }
        }
        views.container.getLocationOnScreen(windowOnScreen);
        int count = pointerIds.length;
        MotionEvent.PointerProperties[] pointers = new MotionEvent.PointerProperties[count];
        MotionEvent.PointerCoords[] coords = new MotionEvent.PointerCoords[count];
        for (int index = 0; index < count; index++) {
            pointers[index] = new MotionEvent.PointerProperties();
            pointers[index].id = pointerIds[index];
            pointers[index].toolType = MotionEvent.TOOL_TYPE_FINGER;
            coords[index] = new MotionEvent.PointerCoords();
            coords[index].x = pointerCoords[4 * index] + windowOnScreen[0];
            coords[index].y = pointerCoords[4 * index + 1] + windowOnScreen[1];
            coords[index].pressure = pointerCoords[4 * index + 2];
            coords[index].size = pointerCoords[4 * index + 3];
        }
        MotionEvent event = MotionEvent.obtain(downTime, eventTime, action, count, pointers,
                coords, 0, 0, 1, 1, device, 0, source, 0);
        event.transform(screenToLocal());
        root.dispatchTouchEvent(event);
        event.recycle();
    }

    private synchronized Matrix screenToLocal() {
        RectF onScreen = new RectF(destFrame);
        onScreen.offset(windowOnScreen[0], windowOnScreen[1]);
        Matrix matrix = new Matrix();
        matrix.setRectToRect(onScreen, new RectF(sourceCrop), Matrix.ScaleToFit.FILL);
        return matrix;
    }

    void setSurroundings(int colorUnder, int appDrags) {
        this.appDrags = appDrags;
        if (this.colorUnder != colorUnder) {
            this.colorUnder = colorUnder;
            root.setBackgroundColor(colorUnder);
        }
    }

    boolean hasAppDrags() {
        return appDrags != 0;
    }

    boolean isAppDrag(boolean isVertical, boolean isForward) {
        int direction = (isVertical ? 2 : 0) + (isForward ? 1 : 0);
        return (appDrags >> direction & 1) != 0;
    }

    boolean isInField() {
        View focused = root.findFocus();
        return focused != null && focused.onCheckIsTextEditor();
    }

    InputConnection connectField(EditorInfo info) {
        View focused = root.findFocus();
        return focused == null ? null : focused.onCreateInputConnection(info);
    }

    void tellField() {
        View focused = standIn.isFocused() ? root.findFocus() : null;
        Rect field = new Rect();
        if (focused != null) {
            focused.getDrawingRect(field);
            root.offsetDescendantRectToMyCoords(focused, field);
        }
        if (field.intersect(0, 0, root.getWidth(), root.getHeight())) {
            views.app.nativeFieldShown(number, field.left, field.top, field.right, field.bottom);
        }
    }

    void returnTouch(int action, int finger, long timeMillis, float screenX, float screenY) {
        views.container.getLocationOnScreen(windowOnScreen);
        views.app.touchReturned(action, finger, timeMillis, screenX - windowOnScreen[0],
                screenY - windowOnScreen[1]);
    }

    void returnWheel(MotionEvent event) {
        views.container.getLocationOnScreen(windowOnScreen);
        InputReader.turnWheel(views.app, event, event.getRawX() - windowOnScreen[0],
                event.getRawY() - windowOnScreen[1]);
    }

    void close() {
        closed = true;
        views.asyncHandler.removeCallbacks(updateLayout);
        views.onClosed(this);
        views.container.removeView(standIn);
        if (viewHost != null) {
            viewHost.release();
            viewHost = null;
        }
    }
}
