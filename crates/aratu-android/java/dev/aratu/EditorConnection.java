package dev.aratu;

import android.text.Editable;
import android.view.KeyEvent;
import android.view.inputmethod.BaseInputConnection;

/** The connection of the input method to the editor. It reports once per batch of edits. */
final class EditorConnection extends BaseInputConnection {
    private final Editor editor;
    private int batchDepth;

    EditorConnection(Editor editor) {
        super(editor, true);
        this.editor = editor;
    }

    @Override
    public Editable getEditable() {
        return editor.content;
    }

    @Override
    public boolean beginBatchEdit() {
        batchDepth++;
        return true;
    }

    @Override
    public boolean endBatchEdit() {
        if (batchDepth > 0) {
            batchDepth--;
        }
        return reportEdit(batchDepth > 0);
    }

    private boolean reportEdit(boolean result) {
        if (batchDepth == 0) {
            editor.reportChanges();
        }
        return result;
    }

    @Override
    public boolean commitText(CharSequence text, int cursor) {
        return reportEdit(super.commitText(text, cursor));
    }

    @Override
    public boolean setComposingText(CharSequence text, int cursor) {
        return reportEdit(super.setComposingText(text, cursor));
    }

    @Override
    public boolean setComposingRegion(int start, int end) {
        return reportEdit(super.setComposingRegion(start, end));
    }

    @Override
    public boolean finishComposingText() {
        return reportEdit(super.finishComposingText());
    }

    @Override
    public boolean deleteSurroundingText(int before, int after) {
        return isErasedAtStart(before, after)
                || reportEdit(super.deleteSurroundingText(before, after));
    }

    @Override
    public boolean deleteSurroundingTextInCodePoints(int before, int after) {
        return isErasedAtStart(before, after)
                || reportEdit(super.deleteSurroundingTextInCodePoints(before, after));
    }

    private boolean isErasedAtStart(int before, int after) {
        return before > 0 && after == 0 && editor.eraseAtStart();
    }

    @Override
    public boolean setSelection(int start, int end) {
        return reportEdit(super.setSelection(start, end));
    }

    @Override
    public boolean performContextMenuAction(int id) {
        return editor.perform(id);
    }

    @Override
    public boolean performEditorAction(int action) {
        editor.app.textSubmitted();
        return true;
    }

    @Override
    public boolean sendKeyEvent(KeyEvent event) {
        boolean isDown = event.getAction() == KeyEvent.ACTION_DOWN;
        switch (event.getKeyCode()) {
            case KeyEvent.KEYCODE_DEL:
                if (isDown) {
                    deleteBackward();
                }
                return true;
            case KeyEvent.KEYCODE_ENTER:
                if (isDown && editor.isMultiline()) {
                    commitText("\n", 1);
                } else if (isDown) {
                    editor.app.textSubmitted();
                }
                return true;
            default:
                return super.sendKeyEvent(event);
        }
    }

    private void deleteBackward() {
        int start = editor.selectionStart();
        int end = editor.selectionEnd();
        if (start != end) {
            editor.content.delete(start, end);
            reportEdit(true);
        } else {
            deleteSurroundingTextInCodePoints(1, 0);
        }
    }
}
