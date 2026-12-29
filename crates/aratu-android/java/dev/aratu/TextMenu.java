package dev.aratu;

import android.content.res.Resources;
import android.graphics.Rect;
import android.view.ActionMode;
import android.view.Menu;
import android.view.MenuItem;
import android.view.View;

/** The floating toolbar of the system for the selection of the editor. */
final class TextMenu extends ActionMode.Callback2 {
    private final Editor editor;
    private final Rect selectionRect = new Rect();
    private ActionMode mode;

    TextMenu(Editor editor) {
        this.editor = editor;
    }

    void show(Rect selection) {
        selectionRect.set(selection);
        if (mode == null) {
            mode = editor.getRootView().startActionMode(this, ActionMode.TYPE_FLOATING);
        } else {
            mode.invalidate();
            mode.invalidateContentRect();
        }
    }

    void hide() {
        ActionMode open = mode;
        mode = null;
        if (open != null) {
            open.finish();
        }
    }

    @Override
    public boolean onCreateActionMode(ActionMode mode, Menu menu) {
        return onPrepareActionMode(mode, menu);
    }

    @Override
    public boolean onPrepareActionMode(ActionMode mode, Menu menu) {
        menu.clear();
        addIfPossible(menu, android.R.id.cut, android.R.string.cut);
        addIfPossible(menu, android.R.id.copy, android.R.string.copy);
        addIfPossible(menu, android.R.id.paste, android.R.string.paste);
        addIfPossible(menu, android.R.id.shareText, titleOfShare());
        addIfPossible(menu, android.R.id.selectAll, android.R.string.selectAll);
        addIfPossible(menu, android.R.id.autofill, android.R.string.autofill);
        return menu.size() > 0;
    }

    // The system has the word in the language of the user, but no public name for it.
    private static int titleOfShare() {
        return Resources.getSystem().getIdentifier("share", "string", "android");
    }

    private void addIfPossible(Menu menu, int id, int title) {
        if (title != Resources.ID_NULL && editor.canPerform(id)) {
            menu.add(Menu.NONE, id, menu.size(), title)
                    .setShowAsAction(MenuItem.SHOW_AS_ACTION_IF_ROOM);
        }
    }

    @Override
    public boolean onActionItemClicked(ActionMode mode, MenuItem item) {
        return editor.perform(item.getItemId());
    }

    @Override
    public void onGetContentRect(ActionMode mode, View view, Rect rect) {
        rect.set(selectionRect);
    }

    @Override
    public void onDestroyActionMode(ActionMode closed) {
        if (mode == closed) {
            mode = null;
            editor.app.menuClosed();
        }
    }
}
