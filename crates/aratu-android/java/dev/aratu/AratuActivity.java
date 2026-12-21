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
import android.view.MotionEvent;
import android.view.WindowInsets;
import android.view.WindowInsetsAnimation;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.view.accessibility.AccessibilityEvent;
import android.view.accessibility.AccessibilityManager;
import android.view.accessibility.AccessibilityManager.AccessibilityStateChangeListener;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityNodeInfo.AccessibilityAction;
import android.view.accessibility.AccessibilityNodeProvider;
import android.view.inputmethod.BaseInputConnection;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.view.inputmethod.InputMethodManager;
import android.widget.Magnifier;
import android.window.OnBackInvokedCallback;
import android.window.OnBackInvokedDispatcher;
import java.text.BreakIterator;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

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
    private Reader reader;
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
        reader = new Reader(this, editor);
        addContentView(reader, new ViewGroup.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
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
            reader.listen();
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

    void showItems(int[] facts, String[] words) {
        runOnUiThread(() -> reader.show(facts, words));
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

    private static native void reading(boolean on);

    private static native void asked(int number, int action, String text);

    private static native void marked(int number, int color, int width);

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
        private AccessibilityNodeProvider seen;

        Editor(Context context) {
            super(context);
            setFocusable(true);
            setFocusableInTouchMode(true);
            setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_NO);
        }

        /** To a service, what has the focus is the field the user sees, and not this. */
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

    /** Something on screen as a service reads it. The numbers are those of the shell. */
    private static final class Item {
        static final int FACTS = 12;
        static final int HEADER = 1;
        static final int BUTTON = 2;
        static final int IMAGE = 3;
        static final int FIELD = 4;
        static final int SCROLLS = 5;
        /** The longest text the system's own views give a service. */
        static final int LONGEST = 100_000;

        final int number;
        final int role;
        final int marks;
        final int inside;
        final Rect frame;
        final int scrolled;
        final int extent;
        final int anchor;
        final int cursor;
        final String label;
        final String value;

        Item(int at, int[] facts, String[] words) {
            int first = at * FACTS;
            number = facts[first];
            role = facts[first + 1];
            marks = facts[first + 2];
            inside = facts[first + 3];
            int corner = first + 4;
            frame = new Rect(
                    facts[corner], facts[corner + 1], facts[corner + 2], facts[corner + 3]);
            scrolled = facts[first + 8];
            extent = facts[first + 9];
            anchor = facts[first + 10];
            cursor = facts[first + 11];
            label = cut(words[at * 2]);
            value = cut(words[at * 2 + 1]);
        }

        private static String cut(String text) {
            if (text.length() <= LONGEST) {
                return text;
            }
            boolean splits = Character.isHighSurrogate(text.charAt(LONGEST - 1));
            return text.substring(0, splits ? LONGEST - 1 : LONGEST);
        }

        boolean isAcross() {
            return (marks & 1) != 0;
        }

        boolean isFocused() {
            return (marks & 2) != 0;
        }

        boolean isSecret() {
            return (marks & 4) != 0;
        }

        boolean hasLines() {
            return (marks & 8) != 0;
        }

        /** What a service steps through; a field's name is not in it. */
        String text() {
            return role == FIELD ? value : label;
        }

        String type() {
            switch (role) {
                case BUTTON:
                    return "android.widget.Button";
                case IMAGE:
                    return "android.widget.ImageView";
                case FIELD:
                    return "android.widget.EditText";
                case SCROLLS:
                    return isAcross()
                            ? "android.widget.HorizontalScrollView"
                            : "android.widget.ScrollView";
                default:
                    return "android.widget.TextView";
            }
        }
    }

    /**
     * A view over the window that shows nothing: accessibility services find in it what native code
     * says is on screen. Nothing is said while no service is on.
     */
    private static final class Reader extends View {
        private static final int NOTHING = -2;
        private static final int ACTIVATE = 0;
        private static final int PAGE_BACK = 1;
        private static final int PAGE_ON = 2;
        private static final int REVEAL = 3;
        private static final int WRITE = 4;
        private static final int UNITS = AccessibilityNodeInfo.MOVEMENT_GRANULARITY_CHARACTER
                | AccessibilityNodeInfo.MOVEMENT_GRANULARITY_WORD
                | AccessibilityNodeInfo.MOVEMENT_GRANULARITY_PARAGRAPH;

        private final Editor editor;
        private final AccessibilityManager services;
        private final AccessibilityStateChangeListener listener = AratuActivity::reading;
        private final Nodes nodes = new Nodes();
        private Item[] items = {};
        private int read = NOTHING;
        private int hovered = NOTHING;
        private int stepped = NOTHING;
        private int step;

        Reader(Context context, Editor editor) {
            super(context);
            this.editor = editor;
            editor.seen = nodes;
            services = context.getSystemService(AccessibilityManager.class);
            setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_YES);
        }

        void listen() {
            services.addAccessibilityStateChangeListener(listener);
            reading(services.isEnabled());
        }

        @Override
        protected void onDetachedFromWindow() {
            services.removeAccessibilityStateChangeListener(listener);
            super.onDetachedFromWindow();
        }

        void show(int[] facts, String[] words) {
            Map<Integer, Item> before = new HashMap<>();
            for (Item item : items) {
                before.put(item.number, item);
            }
            Item[] now = new Item[facts.length / Item.FACTS];
            for (int at = 0; at < now.length; at++) {
                now[at] = new Item(at, facts, words);
            }
            items = now;
            if (read != NOTHING && item(read) == null) {
                read = NOTHING;
                marked(NOTHING, 0, 0);
            }
            AccessibilityEvent changed =
                    new AccessibilityEvent(AccessibilityEvent.TYPE_WINDOW_CONTENT_CHANGED);
            changed.setContentChangeTypes(AccessibilityEvent.CONTENT_CHANGE_TYPE_SUBTREE);
            changed.setSource(this);
            send(changed);
            for (Item item : now) {
                follow(before.get(item.number), item);
            }
        }

        /** Tells what services follow besides what is on screen: focus, scrolling and writing. */
        private void follow(Item before, Item now) {
            if (now.isFocused() && (before == null || !before.isFocused())) {
                tell(now, AccessibilityEvent.TYPE_VIEW_FOCUSED);
            } else if (now.isFocused()) {
                if (!now.value.equals(before.value)) {
                    send(written(before.value, now));
                }
                if (now.anchor != before.anchor || now.cursor != before.cursor) {
                    send(selected(now));
                }
            } else if (before != null && now.scrolled != before.scrolled) {
                AccessibilityEvent event = about(now, AccessibilityEvent.TYPE_VIEW_SCROLLED);
                event.setScrollable(true);
                if (now.isAcross()) {
                    event.setScrollX(now.scrolled);
                    event.setMaxScrollX(now.extent);
                    event.setScrollDeltaX(now.scrolled - before.scrolled);
                } else {
                    event.setScrollY(now.scrolled);
                    event.setMaxScrollY(now.extent);
                    event.setScrollDeltaY(now.scrolled - before.scrolled);
                }
                send(event);
            }
        }

        private AccessibilityEvent written(String before, Item now) {
            String text = now.value;
            int most = Math.min(before.length(), text.length());
            int from = 0;
            while (from < most && before.charAt(from) == text.charAt(from)) {
                from++;
            }
            int after = 0;
            while (after < most - from
                    && before.charAt(before.length() - 1 - after)
                            == text.charAt(text.length() - 1 - after)) {
                after++;
            }
            AccessibilityEvent event = about(now, AccessibilityEvent.TYPE_VIEW_TEXT_CHANGED);
            event.setFromIndex(from);
            event.setRemovedCount(before.length() - from - after);
            event.setAddedCount(text.length() - from - after);
            event.setBeforeText(before);
            event.getText().add(text);
            event.setPassword(now.isSecret());
            return event;
        }

        private AccessibilityEvent selected(Item item) {
            AccessibilityEvent event =
                    about(item, AccessibilityEvent.TYPE_VIEW_TEXT_SELECTION_CHANGED);
            event.setFromIndex(item.anchor);
            event.setToIndex(item.cursor);
            event.setItemCount(item.value.length());
            event.getText().add(item.value);
            event.setPassword(item.isSecret());
            return event;
        }

        private Item item(int number) {
            for (Item item : items) {
                if (item.number == number) {
                    return item;
                }
            }
            return null;
        }

        private AccessibilityEvent about(Item item, int type) {
            AccessibilityEvent event = new AccessibilityEvent(type);
            event.setSource(this, item.number);
            event.setClassName(item.type());
            event.setEnabled(true);
            return event;
        }

        private void tell(Item item, int type) {
            if (item != null) {
                AccessibilityEvent event = about(item, type);
                event.getText().add(item.label);
                send(event);
            }
        }

        private void send(AccessibilityEvent event) {
            if (services.isEnabled() && getParent() != null) {
                event.setPackageName(getContext().getPackageName());
                getParent().requestSendAccessibilityEvent(this, event);
            }
        }

        /** With exploring by touch on, a finger comes as a pointer that hovers. */
        @Override
        protected boolean dispatchHoverEvent(MotionEvent event) {
            int under = NOTHING;
            if (event.getAction() != MotionEvent.ACTION_HOVER_EXIT) {
                for (Item item : items) {
                    if (item.frame.contains((int) event.getX(), (int) event.getY())) {
                        under = item.number;
                    }
                }
            }
            if (under != hovered) {
                Item before = item(hovered);
                hovered = under;
                tell(item(under), AccessibilityEvent.TYPE_VIEW_HOVER_ENTER);
                tell(before, AccessibilityEvent.TYPE_VIEW_HOVER_EXIT);
            }
            return under != NOTHING || super.dispatchHoverEvent(event);
        }

        @Override
        public AccessibilityNodeProvider getAccessibilityNodeProvider() {
            return nodes;
        }

        private final class Nodes extends AccessibilityNodeProvider {
            @Override
            public AccessibilityNodeInfo createAccessibilityNodeInfo(int number) {
                if (number == HOST_VIEW_ID) {
                    return whole();
                }
                Item item = item(number);
                return item == null ? null : node(item);
            }

            @Override
            public boolean performAction(int number, int action, Bundle arguments) {
                Item item = item(number);
                return item == null
                        ? performAccessibilityAction(action, arguments)
                        : act(item, action, arguments == null ? Bundle.EMPTY : arguments);
            }

            @Override
            public AccessibilityNodeInfo findFocus(int focus) {
                boolean reads = focus == AccessibilityNodeInfo.FOCUS_ACCESSIBILITY;
                for (Item item : items) {
                    if (reads ? item.number == read : item.isFocused()) {
                        return node(item);
                    }
                }
                return null;
            }
        }

        private AccessibilityNodeInfo whole() {
            AccessibilityNodeInfo node = new AccessibilityNodeInfo(this);
            onInitializeAccessibilityNodeInfo(node);
            addInside(node, -1);
            return node;
        }

        private void addInside(AccessibilityNodeInfo node, int place) {
            for (Item item : items) {
                if (item.inside == place) {
                    node.addChild(this, item.number);
                }
            }
        }

        private AccessibilityNodeInfo node(Item item) {
            AccessibilityNodeInfo node = new AccessibilityNodeInfo(this, item.number);
            if (item.inside < 0) {
                node.setParent(this);
            } else {
                node.setParent(this, items[item.inside].number);
            }
            node.setPackageName(getContext().getPackageName());
            node.setClassName(item.type());
            node.setEnabled(true);
            node.setVisibleToUser(getGlobalVisibleRect(new Rect()));
            int[] corner = new int[2];
            getLocationOnScreen(corner);
            Rect frame = new Rect(item.frame);
            frame.offset(corner[0], corner[1]);
            node.setBoundsInScreen(frame);
            node.setAccessibilityFocused(item.number == read);
            node.addAction(item.number == read
                    ? AccessibilityAction.ACTION_CLEAR_ACCESSIBILITY_FOCUS
                    : AccessibilityAction.ACTION_ACCESSIBILITY_FOCUS);
            if (item.role == Item.SCROLLS) {
                describeScroll(node, item);
            } else {
                describe(node, item);
            }
            return node;
        }

        private void describeScroll(AccessibilityNodeInfo node, Item item) {
            node.setScrollable(true);
            if (item.scrolled > 0) {
                node.addAction(AccessibilityAction.ACTION_SCROLL_BACKWARD);
                node.addAction(item.isAcross()
                        ? AccessibilityAction.ACTION_SCROLL_LEFT
                        : AccessibilityAction.ACTION_SCROLL_UP);
            }
            if (item.scrolled < item.extent) {
                node.addAction(AccessibilityAction.ACTION_SCROLL_FORWARD);
                node.addAction(item.isAcross()
                        ? AccessibilityAction.ACTION_SCROLL_RIGHT
                        : AccessibilityAction.ACTION_SCROLL_DOWN);
            }
            for (int at = 0; at < items.length; at++) {
                if (items[at] == item) {
                    addInside(node, at);
                }
            }
        }

        private void describe(AccessibilityNodeInfo node, Item item) {
            boolean acts = item.role == Item.BUTTON || item.role == Item.FIELD;
            node.setScreenReaderFocusable(true);
            node.setHeading(item.role == Item.HEADER);
            node.setFocusable(acts);
            node.setClickable(acts);
            node.addAction(AccessibilityAction.ACTION_SHOW_ON_SCREEN);
            if (acts) {
                node.addAction(AccessibilityAction.ACTION_CLICK);
            }
            if (item.role == Item.FIELD) {
                node.setEditable(true);
                node.setFocused(item.isFocused());
                node.setPassword(item.isSecret());
                node.setMultiLine(item.hasLines());
                node.setHintText(item.label);
                node.setShowingHintText(item.value.isEmpty());
                node.setText(item.value.isEmpty() ? item.label : item.value);
                node.addAction(AccessibilityAction.ACTION_SET_TEXT);
            } else if (item.role == Item.IMAGE) {
                node.setContentDescription(item.label);
            } else {
                node.setText(item.label);
            }
            if (!item.text().isEmpty()) {
                node.setMovementGranularities(UNITS);
                node.addAction(AccessibilityAction.ACTION_NEXT_AT_MOVEMENT_GRANULARITY);
                node.addAction(AccessibilityAction.ACTION_PREVIOUS_AT_MOVEMENT_GRANULARITY);
            }
            if (item.isFocused()) {
                describeWriting(node, item);
            } else if (item.number == stepped) {
                node.setTextSelection(step, step);
            }
        }

        private void describeWriting(AccessibilityNodeInfo node, Item item) {
            node.setTextSelection(item.anchor, item.cursor);
            node.addAction(AccessibilityAction.ACTION_SET_SELECTION);
            if (editor.can(android.R.id.cut)) {
                node.addAction(AccessibilityAction.ACTION_CUT);
                node.addAction(AccessibilityAction.ACTION_COPY);
            }
            if (editor.can(android.R.id.paste)) {
                node.addAction(AccessibilityAction.ACTION_PASTE);
            }
            if (!item.hasLines()) {
                node.addAction(AccessibilityAction.ACTION_IME_ENTER);
            }
        }

        private boolean act(Item item, int action, Bundle how) {
            switch (action) {
                case AccessibilityNodeInfo.ACTION_ACCESSIBILITY_FOCUS:
                    Item before = item(read);
                    read = item.number;
                    mark(item);
                    tell(before, AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUS_CLEARED);
                    tell(item, AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUSED);
                    return true;
                case AccessibilityNodeInfo.ACTION_CLEAR_ACCESSIBILITY_FOCUS:
                    if (read == item.number) {
                        read = NOTHING;
                        marked(item.number, 0, 0);
                    }
                    tell(item, AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUS_CLEARED);
                    return true;
                case AccessibilityNodeInfo.ACTION_CLICK:
                    asked(item.number, ACTIVATE, "");
                    tell(item, AccessibilityEvent.TYPE_VIEW_CLICKED);
                    return true;
                case AccessibilityNodeInfo.ACTION_SCROLL_BACKWARD:
                case android.R.id.accessibilityActionScrollUp:
                case android.R.id.accessibilityActionScrollLeft:
                    asked(item.number, PAGE_BACK, "");
                    return true;
                case AccessibilityNodeInfo.ACTION_SCROLL_FORWARD:
                case android.R.id.accessibilityActionScrollDown:
                case android.R.id.accessibilityActionScrollRight:
                    asked(item.number, PAGE_ON, "");
                    return true;
                case android.R.id.accessibilityActionShowOnScreen:
                    asked(item.number, REVEAL, "");
                    return true;
                case AccessibilityNodeInfo.ACTION_NEXT_AT_MOVEMENT_GRANULARITY:
                    return step(item, how, true);
                case AccessibilityNodeInfo.ACTION_PREVIOUS_AT_MOVEMENT_GRANULARITY:
                    return step(item, how, false);
                default:
                    return item.role == Item.FIELD && write(item, action, how);
            }
        }

        /** The system draws no line around what is read in a surface it does not draw. */
        private void mark(Item item) {
            boolean tells = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S;
            float density = getResources().getDisplayMetrics().density;
            marked(
                    item.number,
                    tells ? services.getAccessibilityFocusColor() : 0xbf39b500,
                    tells ? services.getAccessibilityFocusStrokeWidth() : Math.round(4 * density));
        }

        private boolean write(Item item, int action, Bundle how) {
            if (action == AccessibilityNodeInfo.ACTION_SET_TEXT) {
                CharSequence text = how.getCharSequence(
                        AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE);
                asked(item.number, WRITE, text == null ? "" : text.toString());
                return true;
            } else if (!item.isFocused()) {
                return false;
            }
            switch (action) {
                case AccessibilityNodeInfo.ACTION_SET_SELECTION:
                    String from = AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_START_INT;
                    String to = AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_END_INT;
                    int end = editor.cursor();
                    editor.select(how.getInt(from, end), how.getInt(to, end));
                    return true;
                case AccessibilityNodeInfo.ACTION_CUT:
                    return editor.act(android.R.id.cut);
                case AccessibilityNodeInfo.ACTION_COPY:
                    return editor.act(android.R.id.copy);
                case AccessibilityNodeInfo.ACTION_PASTE:
                    return editor.act(android.R.id.paste);
                case android.R.id.accessibilityActionImeEnter:
                    submitted();
                    return true;
                default:
                    return false;
            }
        }

        /** Goes over a character, a word or a paragraph of an item, which is then said. */
        private boolean step(Item item, Bundle how, boolean on) {
            String text = item.text();
            int unit = how.getInt(AccessibilityNodeInfo.ACTION_ARGUMENT_MOVEMENT_GRANULARITY_INT);
            int from = on ? 0 : text.length();
            if (item.isFocused()) {
                from = Math.min(editor.cursor(), text.length());
            } else if (item.number == stepped) {
                from = Math.min(step, text.length());
            }
            int[] part = part(text, unit, from, on);
            if (part == null) {
                return false;
            }
            int to = on ? part[1] : part[0];
            if (item.isFocused()) {
                boolean extend = how.getBoolean(
                        AccessibilityNodeInfo.ACTION_ARGUMENT_EXTEND_SELECTION_BOOLEAN);
                editor.select(extend ? editor.anchor() : to, to);
            } else {
                stepped = item.number;
                step = to;
            }
            AccessibilityEvent event = about(
                    item, AccessibilityEvent.TYPE_VIEW_TEXT_TRAVERSED_AT_MOVEMENT_GRANULARITY);
            event.getText().add(text);
            event.setFromIndex(part[0]);
            event.setToIndex(part[1]);
            event.setMovementGranularity(unit);
            event.setAction(on
                    ? AccessibilityNodeInfo.ACTION_NEXT_AT_MOVEMENT_GRANULARITY
                    : AccessibilityNodeInfo.ACTION_PREVIOUS_AT_MOVEMENT_GRANULARITY);
            send(event);
            return true;
        }

        /** The nearest character, word or paragraph of a text after a place in it, or before. */
        private static int[] part(String text, int unit, int from, boolean on) {
            if (unit == AccessibilityNodeInfo.MOVEMENT_GRANULARITY_PARAGRAPH) {
                return paragraph(text, from, on);
            }
            boolean words = unit == AccessibilityNodeInfo.MOVEMENT_GRANULARITY_WORD;
            BreakIterator breaks = words
                    ? BreakIterator.getWordInstance()
                    : BreakIterator.getCharacterInstance();
            breaks.setText(text);
            int near = from;
            while (near != (on ? text.length() : 0)) {
                int far = on ? breaks.following(near) : breaks.preceding(near);
                int start = Math.min(near, far);
                int end = Math.max(near, far);
                if (!words || isWord(text, start, end)) {
                    return new int[] {start, end};
                }
                near = far;
            }
            return null;
        }

        private static boolean isWord(String text, int start, int end) {
            return text.substring(start, end).codePoints().anyMatch(Character::isLetterOrDigit);
        }

        private static int[] paragraph(String text, int from, boolean on) {
            int near = from;
            if (on) {
                while (near < text.length() && text.charAt(near) == '\n') {
                    near++;
                }
                int end = text.indexOf('\n', near);
                return near == text.length() ? null
                        : new int[] {near, end < 0 ? text.length() : end};
            }
            while (near > 0 && text.charAt(near - 1) == '\n') {
                near--;
            }
            return near == 0 ? null : new int[] {text.lastIndexOf('\n', near - 1) + 1, near};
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
