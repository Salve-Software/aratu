package dev.aratu;

import android.graphics.Point;
import android.graphics.Rect;
import android.view.ActionMode;
import android.view.Menu;
import android.view.MenuItem;
import android.view.View;

/** The menu of something selected in a guest, which only the window has room for. */
final class GuestMenu extends ActionMode.Callback2 {
    private final Guest guest;
    private final View child;
    private final ActionMode.Callback own;

    GuestMenu(Guest guest, View child, ActionMode.Callback own) {
        this.guest = guest;
        this.child = child;
        this.own = own;
    }

    @Override
    public boolean onCreateActionMode(ActionMode mode, Menu menu) {
        return own.onCreateActionMode(mode, menu);
    }

    @Override
    public boolean onPrepareActionMode(ActionMode mode, Menu menu) {
        return own.onPrepareActionMode(mode, menu);
    }

    @Override
    public boolean onActionItemClicked(ActionMode mode, MenuItem item) {
        return own.onActionItemClicked(mode, item);
    }

    @Override
    public void onDestroyActionMode(ActionMode mode) {
        own.onDestroyActionMode(mode);
    }

    @Override
    public void onGetContentRect(ActionMode mode, View window, Rect around) {
        if (own instanceof ActionMode.Callback2) {
            ((ActionMode.Callback2) own).onGetContentRect(mode, child, around);
        } else {
            around.set(0, 0, child.getWidth(), child.getHeight());
        }
        guest.root.offsetDescendantRectToMyCoords(child, around);
        Point corner = guest.corner();
        around.offset(corner.x, corner.y);
    }
}
