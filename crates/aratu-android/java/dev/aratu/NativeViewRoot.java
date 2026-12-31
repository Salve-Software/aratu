package dev.aratu;

import android.annotation.SuppressLint;
import android.app.Activity;
import android.graphics.PointF;
import android.graphics.Rect;
import android.view.ActionMode;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewConfiguration;
import android.view.ViewGroup;
import android.view.WindowInsets;
import android.widget.FrameLayout;

import java.util.ArrayDeque;
import java.util.function.Predicate;

/**
 * The parent of a native view. It holds the end of a tap until the view has the window focus:
 * the keyboard that the tap may ask for only opens for a focused window.
 *
 * <p>The touches that the view does not want, and the drags that it cannot follow, go to the app.
 */
final class NativeViewRoot extends FrameLayout {
    static final long FOCUS_TIMEOUT_MILLIS = 400;
    static final long FOCUS_LOSS_MILLIS = 100;
    private static final float APP_SLOP_DP = 10;
    private static final int HOLD_MILLIS = ViewConfiguration.getLongPressTimeout() - 100;

    private final Activity activity;
    private final NativeViewHost host;
    private final BackOfView back;
    private final ArrayDeque<MotionEvent> heldEvents = new ArrayDeque<>();
    private final Runnable releaseTouches = this::releaseTouches;
    // Longer than the slop of the system, for a view that drags by itself to claim the drag first.
    private final float verticalSlop;
    private final float horizontalSlop;
    private final PointF start = new PointF();
    private final PointF startOnScreen = new PointF();
    private final Runnable takeFocus = this::takeFocus;
    private boolean takesFocus;
    private boolean isUndecided;
    private boolean isForApp;
    private boolean holdsTouches;
    private WindowInsets insets;

    NativeViewRoot(Activity activity, NativeViewHost host, View view) {
        super(activity);
        this.activity = activity;
        this.host = host;
        back = new BackOfView(AratuDelegate.of(activity)::goBack);
        ViewConfiguration configuration = ViewConfiguration.get(activity);
        float density = activity.getResources().getDisplayMetrics().density;
        verticalSlop = Math.max(configuration.getScaledTouchSlop(), APP_SLOP_DP * density);
        horizontalSlop = configuration.getScaledPagingTouchSlop();
        addView(view);
    }

    @Override
    protected void onAttachedToWindow() {
        super.onAttachedToWindow();
        back.listenTo(this);
    }

    @Override
    public boolean restoreDefaultFocus() {
        return !KeyboardOfView.IS_NEEDED && super.restoreDefaultFocus();
    }

    @Override
    public boolean dispatchKeyEvent(KeyEvent event) {
        return super.dispatchKeyEvent(event) || back.take(event);
    }

    @Override
    public boolean onInterceptTouchEvent(MotionEvent event) {
        int action = event.getActionMasked();
        if (action == MotionEvent.ACTION_DOWN) {
            start.set(event.getX(), event.getY());
            startOnScreen.set(event.getRawX(), event.getRawY());
            isForApp = false;
        }
        isUndecided = action == MotionEvent.ACTION_DOWN
                || isUndecided && event.getPointerCount() == 1;
        if (!isUndecided || action != MotionEvent.ACTION_MOVE) {
            return false;
        }
        float across = event.getRawX() - startOnScreen.x;
        float down = event.getRawY() - startOnScreen.y;
        boolean isVertical = Math.abs(down) > Math.abs(across);
        float travel = isVertical ? down : across;
        if (Math.abs(travel) <= (isVertical ? verticalSlop : horizontalSlop)) {
            return false;
        }
        isUndecided = false;
        removeCallbacks(takeFocus);
        isForApp = movesApp(start.x, start.y, isVertical, travel > 0);
        if (isForApp) {
            host.returnTouch(MotionEvent.ACTION_DOWN, event.getPointerId(0), event.getDownTime(),
                    startOnScreen.x, startOnScreen.y);
            returnTouch(event);
        }
        return isForApp;
    }

    private boolean movesApp(float x, float y, boolean isVertical, boolean isForward) {
        int direction = isForward ? -1 : 1;
        return host.isAppDrag(isVertical, isForward)
                && !hasViewAt(this, x, y, isVertical
                        ? view -> view.canScrollVertically(direction)
                        : view -> view.canScrollHorizontally(direction));
    }

    @Override
    public boolean dispatchGenericMotionEvent(MotionEvent event) {
        float down = event.getAxisValue(MotionEvent.AXIS_VSCROLL);
        float across = event.getAxisValue(MotionEvent.AXIS_HSCROLL);
        boolean isForward = down == 0 ? across < 0 : down > 0;
        if (InputReader.isWheel(event)
                && movesApp(event.getX(), event.getY(), down != 0, isForward)) {
            host.returnWheel(event);
            return true;
        }
        return super.dispatchGenericMotionEvent(event);
    }

    @Override
    public boolean shouldDelayChildPressedState() {
        return host.hasAppDrags();
    }

    @Override
    @SuppressLint("ClickableViewAccessibility")
    public boolean onTouchEvent(MotionEvent event) {
        isForApp = true;
        returnTouch(event);
        return true;
    }

    private void returnTouch(MotionEvent event) {
        int action = event.getActionMasked();
        boolean hasAllFingers = action == MotionEvent.ACTION_MOVE;
        int first = hasAllFingers ? 0 : event.getActionIndex();
        int end = hasAllFingers ? event.getPointerCount() : first + 1;
        for (int index = first; index < end; index++) {
            host.returnTouch(action, event.getPointerId(index), event.getEventTime(),
                    event.getRawX(index), event.getRawY(index));
        }
    }

    private static boolean hasViewAt(View view, float x, float y, Predicate<View> isMeant) {
        if (view instanceof ViewGroup) {
            ViewGroup group = (ViewGroup) view;
            for (int index = group.getChildCount() - 1; index >= 0; index--) {
                View child = group.getChildAt(index);
                float childX = x + group.getScrollX() - child.getLeft();
                float childY = y + group.getScrollY() - child.getTop();
                boolean isInside = childX >= 0 && childX < child.getWidth()
                        && childY >= 0 && childY < child.getHeight();
                if (isInside && hasViewAt(child, childX, childY, isMeant)) {
                    return true;
                }
            }
        }
        return isMeant.test(view);
    }

    @Override
    public boolean dispatchTouchEvent(MotionEvent event) {
        int action = event.getActionMasked();
        if (action == MotionEvent.ACTION_DOWN) {
            float x = event.getX();
            float y = event.getY();
            takesFocus = hasViewAt(this, x, y, View::isFocusableInTouchMode);
            postDelayed(takeFocus, HOLD_MILLIS);
        } else if (action == MotionEvent.ACTION_UP && !isForApp) {
            takeFocus();
            if (takesFocus && !hasWindowFocus() && !KeyboardOfView.IS_NEEDED) {
                holdTouches(FOCUS_TIMEOUT_MILLIS);
            }
        }
        if (holdsTouches) {
            heldEvents.add(MotionEvent.obtain(event));
            return true;
        }
        return super.dispatchTouchEvent(event);
    }

    private void takeFocus() {
        removeCallbacks(takeFocus);
        if (takesFocus && !host.surfaceView.isFocused()) {
            host.surfaceView.requestFocus();
        }
    }

    void holdTouches(long timeoutMillis) {
        holdsTouches = true;
        removeCallbacks(releaseTouches);
        postDelayed(releaseTouches, timeoutMillis);
    }

    private void releaseTouches() {
        holdsTouches = false;
        while (!heldEvents.isEmpty()) {
            MotionEvent event = heldEvents.poll();
            super.dispatchTouchEvent(event);
            event.recycle();
        }
    }

    @Override
    public void dispatchWindowFocusChanged(boolean hasFocus) {
        super.dispatchWindowFocusChanged(hasFocus);
        if (hasFocus || !host.surfaceView.isFocused()) {
            post(releaseTouches);
        } else if (holdsTouches) {
            holdTouches(FOCUS_TIMEOUT_MILLIS);
        }
    }

    void setInsets(WindowInsets insets) {
        if (!insets.equals(this.insets)) {
            this.insets = insets;
            super.dispatchApplyWindowInsets(insets);
        }
    }

    // The insets that the system dispatches to an embedded hierarchy are always empty.
    @Override
    public WindowInsets dispatchApplyWindowInsets(WindowInsets empty) {
        return super.dispatchApplyWindowInsets(insets == null ? empty : insets);
    }

    @Override
    public void getWindowVisibleDisplayFrame(Rect frame) {
        frame.set(host.visibleWindowFrame());
    }

    @Override
    public ActionMode startActionModeForChild(
            View child, ActionMode.Callback callback, int type) {
        View window = activity.getWindow().getDecorView();
        return window.startActionMode(new NativeViewMenu(host, child, callback), type);
    }
}
