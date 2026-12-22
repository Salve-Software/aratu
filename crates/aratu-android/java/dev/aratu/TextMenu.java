package dev.aratu;

import android.graphics.Rect;
import android.view.ActionMode;
import android.view.Menu;
import android.view.MenuItem;
import android.view.View;

/** The system's floating menu over what is selected in the editor. */
final class TextMenu extends ActionMode.Callback2 {
    private final Editor field;
    private final Rect area = new Rect();
    private ActionMode shown;

    TextMenu(Editor field) {
        this.field = field;
    }

    void show(Rect where) {
        area.set(where);
        if (shown == null) {
            shown = field.getRootView().startActionMode(this, ActionMode.TYPE_FLOATING);
        } else {
            shown.invalidate();
            shown.invalidateContentRect();
        }
    }

    void hide() {
        ActionMode going = shown;
        shown = null;
        if (going != null) {
            going.finish();
        }
    }

    @Override
    public boolean onCreateActionMode(ActionMode mode, Menu menu) {
        return onPrepareActionMode(mode, menu);
    }

    @Override
    public boolean onPrepareActionMode(ActionMode mode, Menu menu) {
        menu.clear();
        offer(menu, android.R.id.cut, android.R.string.cut);
        offer(menu, android.R.id.copy, android.R.string.copy);
        offer(menu, android.R.id.paste, android.R.string.paste);
        offer(menu, android.R.id.selectAll, android.R.string.selectAll);
        return menu.size() > 0;
    }

    private void offer(Menu menu, int id, int title) {
        if (field.can(id)) {
            menu.add(Menu.NONE, id, menu.size(), title)
                    .setShowAsAction(MenuItem.SHOW_AS_ACTION_IF_ROOM);
        }
    }

    @Override
    public boolean onActionItemClicked(ActionMode mode, MenuItem item) {
        return field.act(item.getItemId());
    }

    @Override
    public void onGetContentRect(ActionMode mode, View view, Rect rect) {
        rect.set(area);
    }

    @Override
    public void onDestroyActionMode(ActionMode mode) {
        if (shown == mode) {
            shown = null;
            Native.menuClosed();
        }
    }
}
