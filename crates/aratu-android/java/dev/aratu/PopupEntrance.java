package dev.aratu;

import android.graphics.Point;
import android.view.View;
import android.view.ViewTreeObserver.OnGlobalLayoutListener;
import android.view.ViewTreeObserver.OnPreDrawListener;

/**
 * Lets the menu of a native view grow out of it. The menu compares where both are on the screen in
 * its first layout, and the view answers as if its own corner was that of the screen. So does the
 * menu until it is drawn.
 */
final class PopupEntrance implements OnGlobalLayoutListener, OnPreDrawListener {
    private final View popup;
    private final Point positionOfView;

    private PopupEntrance(View popup, Point positionOfView) {
        this.popup = popup;
        this.positionOfView = positionOfView;
    }

    static void prepare(View popup, Point positionOfView) {
        PopupEntrance entrance = new PopupEntrance(popup, positionOfView);
        popup.getViewTreeObserver().addOnGlobalLayoutListener(entrance);
        popup.getViewTreeObserver().addOnPreDrawListener(entrance);
    }

    @Override
    public void onGlobalLayout() {
        popup.getViewTreeObserver().removeOnGlobalLayoutListener(this);
        moveTo(-positionOfView.x, -positionOfView.y);
    }

    @Override
    public boolean onPreDraw() {
        popup.getViewTreeObserver().removeOnPreDrawListener(this);
        moveTo(0, 0);
        return true;
    }

    private void moveTo(int left, int top) {
        popup.offsetLeftAndRight(left - popup.getLeft());
        popup.offsetTopAndBottom(top - popup.getTop());
    }
}
