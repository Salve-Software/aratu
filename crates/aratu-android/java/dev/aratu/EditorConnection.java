package dev.aratu;

import android.text.Editable;
import android.view.KeyEvent;
import android.view.inputmethod.BaseInputConnection;

/** The input method's end of the editor; it reports once per batch of edits. */
final class EditorConnection extends BaseInputConnection {
    private final Editor field;
    private int batches;

    EditorConnection(Editor field) {
        super(field, true);
        this.field = field;
    }

    @Override
    public Editable getEditable() {
        return field.content;
    }

    @Override
    public boolean beginBatchEdit() {
        batches++;
        return true;
    }

    @Override
    public boolean endBatchEdit() {
        if (batches > 0) {
            batches--;
        }
        return edited(batches > 0);
    }

    private boolean edited(boolean result) {
        if (batches == 0) {
            field.report();
        }
        return result;
    }

    @Override
    public boolean commitText(CharSequence text, int cursor) {
        return edited(super.commitText(text, cursor));
    }

    @Override
    public boolean setComposingText(CharSequence text, int cursor) {
        return edited(super.setComposingText(text, cursor));
    }

    @Override
    public boolean setComposingRegion(int from, int to) {
        return edited(super.setComposingRegion(from, to));
    }

    @Override
    public boolean finishComposingText() {
        return edited(super.finishComposingText());
    }

    @Override
    public boolean deleteSurroundingText(int before, int after) {
        return edited(super.deleteSurroundingText(before, after));
    }

    @Override
    public boolean deleteSurroundingTextInCodePoints(int before, int after) {
        return edited(super.deleteSurroundingTextInCodePoints(before, after));
    }

    @Override
    public boolean setSelection(int from, int to) {
        return edited(super.setSelection(from, to));
    }

    @Override
    public boolean performContextMenuAction(int id) {
        return field.act(id);
    }

    @Override
    public boolean performEditorAction(int action) {
        Native.submitted();
        return true;
    }

    @Override
    public boolean sendKeyEvent(KeyEvent event) {
        boolean down = event.getAction() == KeyEvent.ACTION_DOWN;
        switch (event.getKeyCode()) {
            case KeyEvent.KEYCODE_DEL:
                if (down) {
                    deleteBack();
                }
                return true;
            case KeyEvent.KEYCODE_ENTER:
                if (down && field.hasLines()) {
                    commitText("\n", 1);
                } else if (down) {
                    Native.submitted();
                }
                return true;
            default:
                return super.sendKeyEvent(event);
        }
    }

    private void deleteBack() {
        int from = field.start();
        int to = field.end();
        if (from != to) {
            field.content.delete(from, to);
            edited(true);
        } else {
            deleteSurroundingTextInCodePoints(1, 0);
        }
    }
}
