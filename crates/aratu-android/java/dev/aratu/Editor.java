package dev.aratu;

import android.content.Context;
import android.content.Intent;
import android.graphics.Rect;
import android.text.Editable;
import android.text.InputType;
import android.text.Selection;
import android.util.SparseArray;
import android.view.KeyEvent;
import android.view.View;
import android.view.ViewStructure;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityNodeProvider;
import android.view.autofill.AutofillValue;
import android.view.inputmethod.BaseInputConnection;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.view.inputmethod.InputMethodManager;

import java.util.function.Consumer;

/**
 * An invisible text field for the input method. The field that the user sees is drawn by native
 * code and mirrors this one.
 */
final class Editor extends View {
    // As much as a `TextView` shares: there is little room between two processes.
    private static final int MAX_SHARED_LENGTH = 100_000;

    final Editable content = Editable.Factory.getInstance().newEditable("");
    final TextMenu menu = new TextMenu(this);
    final FillableFields fillable;
    final Native app;
    private final InsetsController insets;
    private AccessibilityNodeProvider accessNodes;
    private Consumer<Boolean> onActiveChanged = active -> {};
    private boolean active;
    private int inputType = InputType.TYPE_CLASS_TEXT;
    private int action = EditorInfo.IME_ACTION_DONE;
    private boolean editable = true;
    private boolean hasStyles;
    private int seen;
    private String reportedText = "";
    private int reportedAnchor;
    private int reportedCursor;
    private int reportedComposingStart = -1;
    private int reportedComposingEnd = -1;

    Editor(Context context, Native app, InsetsController insets) {
        super(context);
        this.app = app;
        this.insets = insets;
        fillable = new FillableFields(this, app);
        setFocusable(true);
        setFocusableInTouchMode(true);
        setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_NO);
    }

    void setOnActiveChanged(Consumer<Boolean> onActiveChanged) {
        this.onActiveChanged = onActiveChanged;
    }

    void setAccessNodes(AccessibilityNodeProvider nodes) {
        accessNodes = nodes;
    }

    // This view has the input focus, but services have to find it in the field that is drawn.
    @Override
    public AccessibilityNodeProvider getAccessibilityNodeProvider() {
        return new AccessibilityNodeProvider() {
            @Override
            public AccessibilityNodeInfo createAccessibilityNodeInfo(int id) {
                AccessibilityNodeInfo node = new AccessibilityNodeInfo(Editor.this);
                onInitializeAccessibilityNodeInfo(node);
                return node;
            }

            @Override
            public AccessibilityNodeInfo findFocus(int focus) {
                return accessNodes.findFocus(focus);
            }
        };
    }

    @Override
    public void onProvideAutofillVirtualStructure(ViewStructure structure, int flags) {
        fillable.describe(structure);
    }

    @Override
    public void autofill(SparseArray<AutofillValue> values) {
        fillable.fill(values);
    }

    @Override
    public boolean isVisibleToUserForAutofill(int number) {
        return fillable.isShown(number);
    }

    void setHasStyles(boolean hasStyles) {
        this.hasStyles = hasStyles;
    }

    boolean isMultiline() {
        return (inputType & InputType.TYPE_MASK_CLASS) == InputType.TYPE_CLASS_TEXT
                && (inputType & InputType.TYPE_TEXT_FLAG_MULTI_LINE) != 0;
    }

    private boolean isPassword() {
        int variation = inputType & (InputType.TYPE_MASK_CLASS | InputType.TYPE_MASK_VARIATION);
        return variation == (InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD)
                || variation == (InputType.TYPE_CLASS_NUMBER
                        | InputType.TYPE_NUMBER_VARIATION_PASSWORD);
    }

    int selectionStart() {
        return Math.min(Selection.getSelectionStart(content), Selection.getSelectionEnd(content));
    }

    int selectionEnd() {
        return Math.max(Selection.getSelectionStart(content), Selection.getSelectionEnd(content));
    }

    int anchor() {
        return Math.max(0, Selection.getSelectionStart(content));
    }

    int cursor() {
        return Math.max(0, Selection.getSelectionEnd(content));
    }

    void select(int anchor, int cursor) {
        BaseInputConnection.removeComposingSpans(content);
        Selection.setSelection(content, clamp(anchor), clamp(cursor));
        reportChanges();
    }

    void start(String text, int anchor, int cursor, int inputType, int action, boolean editable,
            int number) {
        boolean isOther = !text.contentEquals(content);
        boolean isOtherKind = inputType != this.inputType
                || action != this.action
                || editable != this.editable;
        boolean mustRestart = isOtherKind || isOther && composingStart() >= 0;
        seen = number;
        this.inputType = inputType;
        this.action = action;
        this.editable = editable;
        if (isOther) {
            content.replace(0, content.length(), text);
        }
        BaseInputConnection.removeComposingSpans(content);
        Selection.setSelection(content, clamp(anchor), clamp(cursor));
        markReported();
        if (!active) {
            active = true;
            onActiveChanged.accept(true);
            requestFocus();
            inputMethods().restartInput(this);
            insets.setKeyboardVisible(editable);
        } else if (mustRestart) {
            inputMethods().restartInput(this);
            if (!editable) {
                insets.setKeyboardVisible(false);
            }
        } else {
            inputMethods().updateSelection(this, reportedAnchor, reportedCursor, -1, -1);
        }
    }

    void stop() {
        if (active) {
            finish();
            clearFocus();
            endInputIfSystemKeepsFocus();
            insets.setKeyboardVisible(false);
        }
    }

    private void endInputIfSystemKeepsFocus() {
        if (isFocused()) {
            inputMethods().restartInput(this);
        }
    }

    private void finish() {
        active = false;
        fillable.enter(FillableFields.NONE);
        onActiveChanged.accept(false);
        menu.hide();
        content.clear();
        markReported();
    }

    @Override
    protected void onFocusChanged(boolean hasFocus, int direction, Rect previous) {
        super.onFocusChanged(hasFocus, direction, previous);
        if (!hasFocus && active) {
            finish();
            app.focusLost();
        }
    }

    void showKeyboard() {
        if (onCheckIsTextEditor()) {
            insets.setKeyboardVisible(true);
        }
    }

    void hideKeyboard() {
        if (active) {
            insets.setKeyboardVisible(false);
        }
    }

    boolean canPerform(int actionId) {
        boolean hasSelection = active && selectionStart() < selectionEnd();
        if (actionId == android.R.id.copy || actionId == android.R.id.shareText) {
            return hasSelection && !isPassword();
        } else if (actionId == android.R.id.cut) {
            return hasSelection && !isPassword() && editable;
        } else if (actionId == android.R.id.paste) {
            return active && editable && Clipboard.hasText(getContext());
        } else if (actionId == android.R.id.undo || actionId == android.R.id.redo) {
            return active && editable && hasStyles;
        } else if (actionId == android.R.id.autofill) {
            return active && !hasSelection && fillable.canBeAsked();
        }
        return actionId == android.R.id.selectAll
                && active
                && selectionEnd() - selectionStart() < content.length();
    }

    boolean perform(int actionId) {
        if (!canPerform(actionId)) {
            return false;
        } else if (actionId == android.R.id.autofill) {
            fillable.ask();
            return true;
        }
        int start = selectionStart();
        int end = selectionEnd();
        char letter = hasStyles ? letterOf(actionId) : 0;
        if (letter != 0) {
            app.keyPressed(KeyEvent.KEYCODE_UNKNOWN, letter, actionId == android.R.id.redo,
                    false, true);
            if (actionId != android.R.id.copy) {
                return true;
            }
            Selection.setSelection(content, end);
        } else if (actionId == android.R.id.selectAll) {
            Selection.selectAll(content);
        } else if (actionId == android.R.id.paste) {
            String pasted = Clipboard.read(getContext());
            if (pasted == null) {
                return false;
            }
            content.replace(start, end, pasted);
            Selection.setSelection(content, start + pasted.length());
        } else if (actionId == android.R.id.cut) {
            copy(start, end);
            content.delete(start, end);
        } else {
            if (actionId == android.R.id.copy) {
                copy(start, end);
            } else {
                share(start, end);
            }
            Selection.setSelection(content, end);
        }
        BaseInputConnection.removeComposingSpans(content);
        reportChanges();
        inputMethods().restartInput(this);
        return true;
    }

    @Override
    public boolean onKeyDown(int code, KeyEvent event) {
        boolean isPlain = !hasStyles && event.hasModifiers(KeyEvent.META_CTRL_ON);
        int action = isPlain ? actionOf(code) : 0;
        return action != 0 && perform(action) || super.onKeyDown(code, event);
    }

    private static int actionOf(int code) {
        switch (code) {
            case KeyEvent.KEYCODE_C:
                return android.R.id.copy;
            case KeyEvent.KEYCODE_X:
                return android.R.id.cut;
            case KeyEvent.KEYCODE_V:
                return android.R.id.paste;
            default:
                return 0;
        }
    }

    private static char letterOf(int actionId) {
        if (actionId == android.R.id.copy) {
            return 'c';
        } else if (actionId == android.R.id.cut) {
            return 'x';
        } else if (actionId == android.R.id.paste) {
            return 'v';
        }
        return actionId == android.R.id.undo || actionId == android.R.id.redo ? 'z' : 0;
    }

    boolean eraseAtStart() {
        boolean isAtStart = hasStyles && selectionStart() == 0 && selectionEnd() == 0;
        if (isAtStart) {
            app.keyPressed(KeyEvent.KEYCODE_DEL, 0, false, false, false);
        }
        return isAtStart;
    }

    private void copy(int start, int end) {
        Clipboard.write(getContext(), content.subSequence(start, end).toString(), null);
    }

    private void share(int start, int end) {
        int last = Math.min(end, start + MAX_SHARED_LENGTH);
        Intent intent = new Intent(Intent.ACTION_SEND)
                .setType("text/plain")
                .putExtra(Intent.EXTRA_TEXT, content.subSequence(start, last).toString());
        getContext().startActivity(Intent.createChooser(intent, null));
    }

    void reportChanges() {
        if (!active
                || (content.toString().equals(reportedText)
                        && Selection.getSelectionStart(content) == reportedAnchor
                        && Selection.getSelectionEnd(content) == reportedCursor
                        && composingStart() == reportedComposingStart
                        && composingEnd() == reportedComposingEnd)) {
            return;
        }
        markReported();
        inputMethods().updateSelection(this, reportedAnchor, reportedCursor,
                reportedComposingStart, reportedComposingEnd);
        app.textEdited(seen, reportedText, reportedAnchor, reportedCursor, reportedComposingStart,
                reportedComposingEnd);
    }

    private void markReported() {
        reportedText = content.toString();
        reportedAnchor = Selection.getSelectionStart(content);
        reportedCursor = Selection.getSelectionEnd(content);
        reportedComposingStart = composingStart();
        reportedComposingEnd = composingEnd();
    }

    private int composingStart() {
        return BaseInputConnection.getComposingSpanStart(content);
    }

    private int composingEnd() {
        return BaseInputConnection.getComposingSpanEnd(content);
    }

    private int clamp(int offset) {
        return Math.max(0, Math.min(offset, content.length()));
    }

    private InputMethodManager inputMethods() {
        return getContext().getSystemService(InputMethodManager.class);
    }

    private boolean isStepOfApp(int code, KeyEvent event) {
        return onCheckIsTextEditor()
                && (code == KeyEvent.KEYCODE_Z || code == KeyEvent.KEYCODE_Y)
                && event.isCtrlPressed()
                && !event.isAltPressed();
    }

    // Before Android 13 only this method gets the back key ahead of the input method.
    @Override
    public boolean onKeyPreIme(int code, KeyEvent event) {
        if (isStepOfApp(code, event)) {
            if (event.getAction() == KeyEvent.ACTION_DOWN) {
                app.keyPressed(code, event.getUnicodeChar(0), event.isShiftPressed(), false, true);
            }
            return true;
        }
        if (code != KeyEvent.KEYCODE_BACK || !insets.isKeyboardVisible()) {
            return super.onKeyPreIme(code, event);
        }
        if (event.getAction() == KeyEvent.ACTION_UP && !event.isCanceled()) {
            insets.setKeyboardVisible(false);
        }
        return true;
    }

    @Override
    public boolean onCheckIsTextEditor() {
        return active && editable;
    }

    @Override
    public InputConnection onCreateInputConnection(EditorInfo info) {
        if (!onCheckIsTextEditor()) {
            return null;
        }
        info.inputType = inputType;
        info.imeOptions = (isMultiline() ? EditorInfo.IME_FLAG_NO_ENTER_ACTION : action)
                | EditorInfo.IME_FLAG_NO_FULLSCREEN
                | EditorInfo.IME_FLAG_NO_EXTRACT_UI;
        info.initialSelStart = Selection.getSelectionStart(content);
        info.initialSelEnd = Selection.getSelectionEnd(content);
        info.setInitialSurroundingText(content);
        return new EditorConnection(this);
    }
}
