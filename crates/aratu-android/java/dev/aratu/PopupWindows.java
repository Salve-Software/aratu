package dev.aratu;

import android.graphics.Point;
import android.graphics.Rect;
import android.view.Display;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowManager;
import android.widget.PopupWindow;

import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;

/**
 * Shows the menus of native views in the window of the activity. The system would show them in the
 * surface of their view, which ends where the view does.
 *
 * <p>A menu still finds the parameters that it wrote, with its place in the view.
 */
final class PopupWindows implements WindowManager {
    private final NativeViews views;
    private final WindowManager ofActivity;
    private final Map<View, NativeViewHost> open = new ConcurrentHashMap<>();

    PopupWindows(NativeViews views) {
        this.views = views;
        ofActivity = views.activity.getWindowManager();
    }

    // Others that ask for the service need that of the system: a dialog casts it to its own class.
    static boolean isAskedByPopup() {
        boolean isInQuestion = false;
        for (StackTraceElement frame : new Throwable().getStackTrace()) {
            boolean isQuestion = frame.getMethodName().equals("getSystemService");
            if (isInQuestion && !isQuestion) {
                return frame.getClassName().equals(PopupWindow.class.getName());
            }
            isInQuestion |= isQuestion;
        }
        return false;
    }

    // Most menus take the end of the view for that of the window when they look for room below it,
    // so the room above is told to be at least as much.
    Rect visibleFrameFrom(NativeViewHost host) {
        Rect frame = new Rect();
        views.container.getWindowVisibleDisplayFrame(frame);
        Point position = positionOnScreen(host);
        frame.offset(-position.x, -position.y);
        frame.top = Math.min(frame.top, host.root.getHeight() - frame.bottom);
        return frame;
    }

    private Point positionOnScreen(NativeViewHost host) {
        int[] window = new int[2];
        views.container.getLocationOnScreen(window);
        Point position = host.positionInWindow();
        position.offset(window[0], window[1]);
        return position;
    }

    @Override
    public void addView(View popup, ViewGroup.LayoutParams parameters) {
        NativeViewHost host = views.hostOf(((WindowManager.LayoutParams) parameters).token);
        if (host == null) {
            ofActivity.addView(popup, parameters);
            return;
        }
        ofActivity.addView(popup, inWindow(host, parameters));
        popup.setLayoutParams(parameters);
        open.put(popup, host);
        PopupEntrance.prepare(popup, positionOnScreen(host));
    }

    @Override
    public void updateViewLayout(View popup, ViewGroup.LayoutParams parameters) {
        NativeViewHost host = open.get(popup);
        if (host == null) {
            ofActivity.updateViewLayout(popup, parameters);
            return;
        }
        ofActivity.updateViewLayout(popup, inWindow(host, parameters));
        popup.setLayoutParams(parameters);
    }

    private WindowManager.LayoutParams inWindow(NativeViewHost host, ViewGroup.LayoutParams own) {
        WindowManager.LayoutParams moved = new WindowManager.LayoutParams();
        moved.copyFrom((WindowManager.LayoutParams) own);
        moved.token = views.activity.getWindow().getDecorView().getWindowToken();
        Point position = host.positionInWindow();
        if ((moved.gravity & Gravity.HORIZONTAL_GRAVITY_MASK) == Gravity.LEFT) {
            moved.x += position.x;
        }
        if ((moved.gravity & Gravity.VERTICAL_GRAVITY_MASK) == Gravity.TOP) {
            moved.y += position.y;
        }
        return moved;
    }

    void follow(NativeViewHost host) {
        if (open.containsValue(host)) {
            views.asyncHandler.post(() -> moveWith(host));
        }
    }

    private void moveWith(NativeViewHost host) {
        open.forEach((popup, owner) -> {
            if (owner == host) {
                updateViewLayout(popup, popup.getLayoutParams());
            }
        });
    }

    @Override
    public void removeView(View popup) {
        open.remove(popup);
        ofActivity.removeView(popup);
    }

    @Override
    public void removeViewImmediate(View popup) {
        open.remove(popup);
        ofActivity.removeViewImmediate(popup);
    }

    @Override
    @SuppressWarnings("deprecation")
    public Display getDefaultDisplay() {
        return ofActivity.getDefaultDisplay();
    }
}
