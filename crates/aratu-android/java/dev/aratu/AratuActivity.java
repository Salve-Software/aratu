package dev.aratu;

import android.app.Activity;
import android.app.NativeActivity;
import android.content.ClipData;
import android.content.ClipDescription;
import android.content.ClipboardManager;
import android.content.Context;
import android.graphics.Insets;
import android.graphics.Rect;
import android.os.Build;
import android.os.Bundle;
import android.text.Editable;
import android.text.InputType;
import android.text.Selection;
import android.view.ActionMode;
import android.view.Choreographer;
import android.view.HapticFeedbackConstants;
import android.view.KeyEvent;
import android.view.Menu;
import android.view.MenuItem;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowInsets;
import android.view.WindowInsetsAnimation;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.view.inputmethod.BaseInputConnection;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.view.inputmethod.InputMethodManager;
import android.widget.Magnifier;
import android.window.OnBackInvokedCallback;
import android.window.OnBackInvokedDispatcher;
import java.util.List;

/**
 * The activity an app runs in. The native library draws and takes touches and keys; this hears
 * what only Java can, the edges of the window and the input method, and passes it on.
 *
 * <p>Native code calls {@link #connect} once its side of the natives is registered; nothing is
 * passed before that.
 */
public final class AratuActivity extends NativeActivity {
    private static final int COVERING = WindowInsets.Type.systemBars()
            | WindowInsets.Type.displayCutout()
            | WindowInsets.Type.ime();

    private Editor editor;
    private Magnifier loupe;
    private Insets edges = Insets.NONE;
    private int moving;
    private boolean connected;
    private boolean goesBack;

    /** Targets below 35 keep the window off the system bars and the cutout unless told not to. */
    @SuppressWarnings("deprecation")
    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        editor = new Editor(this);
        addContentView(editor, new ViewGroup.LayoutParams(1, 1));
        getWindow().setDecorFitsSystemWindows(false);
        WindowManager.LayoutParams window = getWindow().getAttributes();
        window.layoutInDisplayCutoutMode =
                WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS;
        getWindow().setAttributes(window);
        View decor = getWindow().getDecorView();
        decor.setOnApplyWindowInsetsListener((view, insets) -> {
            edges = insets.getInsets(COVERING);
            if (moving == 0) {
                tellEdges();
            }
            return view.onApplyWindowInsets(insets);
        });
        decor.setWindowInsetsAnimationCallback(new Following());
    }

    /**
     * Follows the keyboard and the bars as they slide: the final edges come before the
     * animation, so while one runs only its frames are told, and the final ones at its end.
     */
    private final class Following extends WindowInsetsAnimation.Callback {
        Following() {
            super(DISPATCH_MODE_CONTINUE_ON_SUBTREE);
        }

        @Override
        public void onPrepare(WindowInsetsAnimation animation) {
            if ((animation.getTypeMask() & COVERING) != 0) {
                moving++;
            }
        }

        @Override
        public WindowInsets onProgress(WindowInsets insets, List<WindowInsetsAnimation> running) {
            if (moving > 0) {
                Insets now = insets.getInsets(COVERING);
                if (connected) {
                    edgesChanged(now.left, now.top, now.right, now.bottom);
                }
            }
            return insets;
        }

        @Override
        public void onEnd(WindowInsetsAnimation animation) {
            if ((animation.getTypeMask() & COVERING) != 0) {
                moving--;
                if (moving == 0) {
                    tellEdges();
                }
            }
        }
    }

    private void tellEdges() {
        if (connected) {
            edgesChanged(edges.left, edges.top, edges.right, edges.bottom);
        }
    }

    // Called by native code, from its own thread.

    void connect() {
        runOnUiThread(() -> {
            connected = true;
            tellEdges();
        });
    }

    void edit(String content, int anchor, int cursor, int kind) {
        runOnUiThread(() -> editor.hold(content, anchor, cursor, kind));
    }

    void stopEditing() {
        runOnUiThread(() -> editor.release());
    }

    void showKeyboard() {
        runOnUiThread(() -> editor.showKeyboard());
    }

    void showMenu(int left, int top, int right, int bottom) {
        runOnUiThread(() -> editor.menu.show(new Rect(left, top, right, bottom)));
    }

    void hideMenu() {
        runOnUiThread(() -> editor.menu.hide());
    }

    void showLoupe(float x, float y) {
        runOnUiThread(() -> {
            if (loupe == null) {
                loupe = new Magnifier.Builder(getWindow().getDecorView()).build();
                Choreographer.getInstance().postFrameCallback(this::refreshLoupe);
            }
            loupe.show(x, y);
        });
    }

    /** The loupe copies what the window shows, which comes a frame or two after it is moved. */
    private void refreshLoupe(long time) {
        if (loupe != null) {
            loupe.update();
            Choreographer.getInstance().postFrameCallback(this::refreshLoupe);
        }
    }

    void hideLoupe() {
        runOnUiThread(() -> {
            if (loupe != null) {
                loupe.dismiss();
                loupe = null;
            }
        });
    }

    void buzz() {
        runOnUiThread(() -> getWindow().getDecorView()
                .performHapticFeedback(HapticFeedbackConstants.LONG_PRESS));
    }

    void setDarkIcons(boolean dark) {
        runOnUiThread(() -> {
            WindowInsetsController bars = getWindow().getInsetsController();
            int icons = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS
                    | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
            if (bars != null) {
                bars.setSystemBarsAppearance(dark ? icons : 0, icons);
            }
        });
    }

    void setGoesBack(boolean inside) {
        runOnUiThread(() -> {
            if (inside != goesBack && Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                BackGesture.listen(this, inside);
            }
            goesBack = inside;
        });
    }

    @SuppressWarnings("deprecation")
    void leave() {
        runOnUiThread(() -> super.onBackPressed());
    }

    /**
     * Hears the back gesture only while it leads somewhere in the app, so that otherwise the
     * system shows where it leaves to. Apart from the activity for systems before 33, which have
     * neither class.
     */
    private static final class BackGesture {
        private static final OnBackInvokedCallback HEARD = AratuActivity::wentBack;

        static void listen(Activity activity, boolean on) {
            OnBackInvokedDispatcher gestures = activity.getOnBackInvokedDispatcher();
            if (on) {
                gestures.registerOnBackInvokedCallback(
                        OnBackInvokedDispatcher.PRIORITY_DEFAULT, HEARD);
            } else {
                gestures.unregisterOnBackInvokedCallback(HEARD);
            }
        }
    }

    // Registered by native code before it calls `connect`.

    private static native void edgesChanged(int left, int top, int right, int bottom);

    private static native void edited(
            String content, int anchor, int cursor, int composingFrom, int composingTo);

    private static native void submitted();

    private static native void wentBack();

    private static native void menuClosed();

    /**
     * An invisible text field the input method writes into. The native field the user sees
     * mirrors it: each change is passed on whole, and a change made there replaces it whole.
     */
    private final class Editor extends View {
        private final Editable content = Editable.Factory.getInstance().newEditable("");
        private final TextMenu menu = new TextMenu(this);
        private boolean holding;
        private int kind = InputType.TYPE_CLASS_TEXT;
        private String told = "";
        private int toldAnchor;
        private int toldCursor;
        private int toldFrom = -1;
        private int toldTo = -1;

        Editor(Context context) {
            super(context);
            setFocusable(true);
            setFocusableInTouchMode(true);
        }

        private InputMethodManager methods() {
            return getContext().getSystemService(InputMethodManager.class);
        }

        /** Whether Enter breaks the line rather than sending what was written. */
        boolean hasLines() {
            return (kind & InputType.TYPE_MASK_CLASS) == InputType.TYPE_CLASS_TEXT
                    && (kind & InputType.TYPE_TEXT_FLAG_MULTI_LINE) != 0;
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

        private ClipboardManager clips() {
            return getContext().getSystemService(ClipboardManager.class);
        }

        /** Whether something can be done now with what is selected, by the id the system gives it. */
        boolean can(int id) {
            boolean selects = holding && start() < end();
            if (id == android.R.id.cut || id == android.R.id.copy) {
                return selects && !isSecret();
            } else if (id == android.R.id.paste) {
                ClipDescription clip = clips().getPrimaryClipDescription();
                return holding && clip != null && clip.hasMimeType("text/*");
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

        void hold(String text, int anchor, int cursor, int kind) {
            boolean rewritten = !text.contentEquals(content) || kind != this.kind;
            this.kind = kind;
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
                showKeyboard();
            } else if (rewritten) {
                methods().restartInput(this);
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
            WindowInsetsController bars = getWindowInsetsController();
            if (bars != null) {
                bars.hide(WindowInsets.Type.ime());
            }
        }

        void showKeyboard() {
            WindowInsetsController bars = getWindowInsetsController();
            if (holding && bars != null) {
                bars.show(WindowInsets.Type.ime());
            }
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
            edited(told, toldAnchor, toldCursor, toldFrom, toldTo);
        }

        @Override
        public boolean onCheckIsTextEditor() {
            return true;
        }

        @Override
        public InputConnection onCreateInputConnection(EditorInfo info) {
            info.inputType = kind;
            info.imeOptions = (hasLines() ? EditorInfo.IME_FLAG_NO_ENTER_ACTION : EditorInfo.IME_ACTION_DONE)
                    | EditorInfo.IME_FLAG_NO_FULLSCREEN
                    | EditorInfo.IME_FLAG_NO_EXTRACT_UI;
            info.initialSelStart = Selection.getSelectionStart(content);
            info.initialSelEnd = Selection.getSelectionEnd(content);
            info.setInitialSurroundingText(content);
            return new Connection(this);
        }
    }

    /** The system's floating menu over what is selected in the editor. */
    private final class TextMenu extends ActionMode.Callback2 {
        private final Editor field;
        private final Rect area = new Rect();
        private ActionMode shown;

        TextMenu(Editor field) {
            this.field = field;
        }

        void show(Rect where) {
            area.set(where);
            if (shown == null) {
                shown = getWindow().getDecorView().startActionMode(this, ActionMode.TYPE_FLOATING);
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
                menuClosed();
            }
        }
    }

    /** The input method's end of the editor; it reports once per batch of edits. */
    private final class Connection extends BaseInputConnection {
        private final Editor field;
        private int batches;

        Connection(Editor field) {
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
            submitted();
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
                        submitted();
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
}
