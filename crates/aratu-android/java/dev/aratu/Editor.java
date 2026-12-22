package dev.aratu;

import android.content.ClipData;
import android.content.ClipDescription;
import android.content.ClipboardManager;
import android.content.Context;
import android.text.Editable;
import android.text.InputType;
import android.text.Selection;
import android.view.KeyEvent;
import android.view.View;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityNodeProvider;
import android.view.inputmethod.BaseInputConnection;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.view.inputmethod.InputMethodManager;

/**
 * An invisible text field the input method writes into. The native field the user sees
 * mirrors it: each change is passed on whole, and a change made there replaces it whole.
 */
final class Editor extends View {
    final Editable content = Editable.Factory.getInstance().newEditable("");
    final TextMenu menu = new TextMenu(this);
    private final Edges edges;
    private boolean holding;
    private int kind = InputType.TYPE_CLASS_TEXT;
    private boolean writes = true;
    private String told = "";
    private int toldAnchor;
    private int toldCursor;
    private int toldFrom = -1;
    private int toldTo = -1;
    private AccessibilityNodeProvider seen;

    Editor(Context context, Edges edges) {
        super(context);
        this.edges = edges;
        setFocusable(true);
        setFocusableInTouchMode(true);
        setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_NO);
    }

    /** Who has the field the user sees, which is what has the focus to a service, and not this. */
    void setSeen(AccessibilityNodeProvider seen) {
        this.seen = seen;
    }

    @Override
    public AccessibilityNodeProvider getAccessibilityNodeProvider() {
        return new AccessibilityNodeProvider() {
            @Override
            public AccessibilityNodeInfo createAccessibilityNodeInfo(int number) {
                AccessibilityNodeInfo node = new AccessibilityNodeInfo(Editor.this);
                onInitializeAccessibilityNodeInfo(node);
                return node;
            }

            @Override
            public AccessibilityNodeInfo findFocus(int focus) {
                return seen.findFocus(focus);
            }
        };
    }

    private InputMethodManager methods() {
        return getContext().getSystemService(InputMethodManager.class);
    }

    /** Whether Enter breaks the line rather than sending what was written. */
    boolean hasLines() {
        return (kind & InputType.TYPE_MASK_CLASS) == InputType.TYPE_CLASS_TEXT
                && (kind & InputType.TYPE_TEXT_FLAG_MULTI_LINE) != 0;
    }

    /** Whether the field takes writing; one that does not is only selected and copied. */
    boolean writes() {
        return writes;
    }

    boolean isSecret() {
        int variation = kind & (InputType.TYPE_MASK_CLASS | InputType.TYPE_MASK_VARIATION);
        return variation == (InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD)
                || variation == (InputType.TYPE_CLASS_NUMBER
                        | InputType.TYPE_NUMBER_VARIATION_PASSWORD);
    }

    int start() {
        return Math.min(Selection.getSelectionStart(content), Selection.getSelectionEnd(content));
    }

    int end() {
        return Math.max(Selection.getSelectionStart(content), Selection.getSelectionEnd(content));
    }

    int anchor() {
        return Math.max(0, Selection.getSelectionStart(content));
    }

    int cursor() {
        return Math.max(0, Selection.getSelectionEnd(content));
    }

    /** Selects from one place to another, and passes it on. */
    void select(int anchor, int cursor) {
        BaseInputConnection.removeComposingSpans(content);
        Selection.setSelection(content, within(anchor), within(cursor));
        report();
    }

    private ClipboardManager clips() {
        return getContext().getSystemService(ClipboardManager.class);
    }

    /** Whether something can be done now with what is selected, by the id the system gives it. */
    boolean can(int id) {
        boolean selects = holding && start() < end();
        if (id == android.R.id.copy) {
            return selects && !isSecret();
        } else if (id == android.R.id.cut) {
            return selects && !isSecret() && writes();
        } else if (id == android.R.id.paste) {
            ClipDescription clip = clips().getPrimaryClipDescription();
            return holding && writes() && clip != null && clip.hasMimeType("text/*");
        }
        return id == android.R.id.selectAll && holding && end() - start() < content.length();
    }

    /** Does it, as the menu or the keyboard ask, and passes on what it left. */
    boolean act(int id) {
        if (!can(id)) {
            return false;
        }
        int from = start();
        int to = end();
        if (id == android.R.id.selectAll) {
            Selection.selectAll(content);
        } else if (id == android.R.id.paste) {
            ClipData clip = clips().getPrimaryClip();
            if (clip == null || clip.getItemCount() == 0) {
                return false;
            }
            String pasted = clip.getItemAt(0).coerceToText(getContext()).toString();
            content.replace(from, to, pasted);
            Selection.setSelection(content, from + pasted.length());
        } else {
            String taken = content.subSequence(from, to).toString();
            clips().setPrimaryClip(ClipData.newPlainText(null, taken));
            if (id == android.R.id.cut) {
                content.delete(from, to);
            } else {
                Selection.setSelection(content, to);
            }
        }
        BaseInputConnection.removeComposingSpans(content);
        report();
        methods().restartInput(this);
        return true;
    }

    void hold(String text, int anchor, int cursor, int kind, boolean writes) {
        boolean rewritten =
                !text.contentEquals(content) || kind != this.kind || writes != this.writes;
        this.kind = kind;
        this.writes = writes;
        if (rewritten) {
            content.replace(0, content.length(), text);
        }
        BaseInputConnection.removeComposingSpans(content);
        Selection.setSelection(content, within(anchor), within(cursor));
        remember();
        if (!holding) {
            holding = true;
            requestFocus();
            methods().restartInput(this);
            edges.lead(writes());
        } else if (rewritten) {
            methods().restartInput(this);
            if (!writes()) {
                edges.lead(false);
            }
        } else {
            methods().updateSelection(this, toldAnchor, toldCursor, -1, -1);
        }
    }

    void release() {
        if (!holding) {
            return;
        }
        holding = false;
        menu.hide();
        clearFocus();
        content.clear();
        remember();
        edges.lead(false);
    }

    void showKeyboard() {
        if (holding && writes()) {
            edges.lead(true);
        }
    }

    /** Before 33 this is where going back is heard ahead of the input method. */
    @Override
    public boolean onKeyPreIme(int code, KeyEvent event) {
        if (code != KeyEvent.KEYCODE_BACK || !edges.hasKeyboard()) {
            return super.onKeyPreIme(code, event);
        }
        if (event.getAction() == KeyEvent.ACTION_UP && !event.isCanceled()) {
            edges.lead(false);
        }
        return true;
    }

    private int within(int offset) {
        return Math.max(0, Math.min(offset, content.length()));
    }

    private void remember() {
        told = content.toString();
        toldAnchor = Selection.getSelectionStart(content);
        toldCursor = Selection.getSelectionEnd(content);
        toldFrom = BaseInputConnection.getComposingSpanStart(content);
        toldTo = BaseInputConnection.getComposingSpanEnd(content);
    }

    /** Passes on what the input method changed since the last time, once. */
    void report() {
        if (!holding
                || (content.toString().equals(told)
                        && Selection.getSelectionStart(content) == toldAnchor
                        && Selection.getSelectionEnd(content) == toldCursor
                        && BaseInputConnection.getComposingSpanStart(content) == toldFrom
                        && BaseInputConnection.getComposingSpanEnd(content) == toldTo)) {
            return;
        }
        remember();
        methods().updateSelection(this, toldAnchor, toldCursor, toldFrom, toldTo);
        Native.edited(told, toldAnchor, toldCursor, toldFrom, toldTo);
    }

    @Override
    public boolean onCheckIsTextEditor() {
        return writes();
    }

    @Override
    public InputConnection onCreateInputConnection(EditorInfo info) {
        if (!writes()) {
            return null;
        }
        info.inputType = kind;
        info.imeOptions = (hasLines() ? EditorInfo.IME_FLAG_NO_ENTER_ACTION : EditorInfo.IME_ACTION_DONE)
                | EditorInfo.IME_FLAG_NO_FULLSCREEN
                | EditorInfo.IME_FLAG_NO_EXTRACT_UI;
        info.initialSelStart = Selection.getSelectionStart(content);
        info.initialSelEnd = Selection.getSelectionEnd(content);
        info.setInitialSurroundingText(content);
        return new EditorConnection(this);
    }
}
