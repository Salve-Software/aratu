package dev.aratu;

import android.accessibilityservice.AccessibilityServiceInfo;
import android.app.Activity;
import android.graphics.Insets;
import android.graphics.PixelFormat;
import android.graphics.Rect;
import android.graphics.Region;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;
import android.view.ActionMode;
import android.view.AttachedSurfaceControl;
import android.view.Menu;
import android.view.MenuItem;
import android.view.MotionEvent;
import android.view.SurfaceControl;
import android.view.SurfaceControlViewHost;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowInsets;
import android.view.WindowInsetsAnimation;
import android.view.accessibility.AccessibilityManager;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.widget.FrameLayout;

import java.util.ArrayDeque;
import java.util.List;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;

/**
 * Views of the app's under what native code draws, which leaves a hole over each. A view is in a
 * hierarchy of its own, that the system draws in a surface of its own, and hangs from a {@link
 * SurfaceView}, which has the system keep it under the window and give it keys and the input
 * method. The surface is moved from the thread that draws, with the frame that has the hole; the
 * view it hangs from is taken there once all is at rest.
 *
 * <p>The window leaves the touches on a guest to it where nothing is over it, from 33: a touch on
 * the window has the system give that the keys, whoever has them under it. Any other is handed
 * over, and the keys after it.
 */
final class Guests {
    /** Numbers told of each guest in a frame: which, its size, what of it shows, and where to. */
    private static final int FACTS = 11;
    /** How long after the last frame that moved a guest it is at rest, in milliseconds. */
    private static final long REST = 150;
    /** How long a touch waits at most for the guest to have the keys. */
    private static final long KEYS = 400;
    /** How long after a touch on the window the system may take the keys from a guest. */
    private static final long LOSS = 100;
    /** How long a guest that left stays under the window, for no frame to have a hole over it. */
    private static final long FAREWELL = 200;

    /** What of the window's edges a guest is told of. */
    private static final int[] EDGES = {
        WindowInsets.Type.statusBars(),
        WindowInsets.Type.navigationBars(),
        WindowInsets.Type.displayCutout(),
        WindowInsets.Type.ime(),
    };

    private final Activity activity;
    private final FrameLayout room;
    private final Handler ahead = Handler.createAsync(Looper.getMainLooper());
    private final Map<Integer, Guest> guests = new ConcurrentHashMap<>();
    private final AccessibilityManager services;
    private final AccessibilityManager.AccessibilityStateChangeListener listener =
            on -> open(this.open);
    /** What was told last, for a guest that comes once a frame has a place for it. */
    private volatile int[] last = {};
    /** What of the window is left to guests, as it was told last. */
    private int[] open = {};
    /** The guest a touch on the window was handed to last, until the keys are its again. */
    private Guest touched;

    Guests(Activity activity) {
        this.activity = activity;
        services = activity.getSystemService(AccessibilityManager.class);
        services.addAccessibilityStateChangeListener(listener);
        room = new FrameLayout(activity) {
            @Override
            protected void onDetachedFromWindow() {
                services.removeAccessibilityStateChangeListener(listener);
                super.onDetachedFromWindow();
            }
        };
        ViewGroup content = activity.findViewById(android.R.id.content);
        content.addView(room, 0, new ViewGroup.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
    }

    /**
     * Leaves touches to guests in parts of the window: for each, how many rectangles are not in
     * it, its own, and those.
     */
    void open(int[] facts) {
        open = facts;
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) {
            return;
        }
        Region left = new Region();
        for (int at = 0; at < facts.length; at += 5 + 4 * facts[at]) {
            Region own = new Region(rect(facts, at + 1));
            for (int over = 0; over < facts[at]; over++) {
                own.op(rect(facts, at + 5 + 4 * over), Region.Op.DIFFERENCE);
            }
            left.op(own, Region.Op.UNION);
        }
        Region ours = new Region(0, 0, Short.MAX_VALUE, Short.MAX_VALUE);
        ours.op(left, Region.Op.DIFFERENCE);
        AttachedSurfaceControl window = room.getRootSurfaceControl();
        if (window != null) {
            window.setTouchableRegion(left.isEmpty() || isRead() ? null : ours);
        }
    }

    /**
     * Whether a service has someone use the app, or a test does: to one, what is not in the
     * window's own touches does not show. Other services do not look at what shows.
     */
    private boolean isRead() {
        List<AccessibilityServiceInfo> running = services.getEnabledAccessibilityServiceList(
                AccessibilityServiceInfo.FEEDBACK_ALL_MASK);
        boolean assists = running.isEmpty();
        for (AccessibilityServiceInfo service : running) {
            assists |= service.isAccessibilityTool();
        }
        return services.isEnabled() && assists;
    }

    private static Rect rect(int[] facts, int at) {
        return new Rect(facts[at], facts[at + 1], facts[at + 2], facts[at + 3]);
    }

    /** Has a view be the guest of a number from now on. */
    void bring(int number, long serial, View view) {
        leave(guests.put(number, new Guest(serial, view)));
        place(last);
    }

    void leave(int number) {
        leave(guests.remove(number));
    }

    private void leave(Guest gone) {
        if (gone != null) {
            ahead.postDelayed(gone::close, FAREWELL);
        }
    }

    /** Puts the guests where a frame has them, from the thread that shows it. */
    void place(int[] facts) {
        last = facts;
        SurfaceControl.Transaction moves = new SurfaceControl.Transaction();
        for (int at = 0; at + FACTS <= facts.length; at += FACTS) {
            Guest guest = guests.get(facts[at]);
            if (guest != null) {
                guest.take(facts, at, moves);
            }
        }
        moves.apply();
    }

    /** Hands a guest what a finger does, told in pixels of the window. */
    void touch(int number, long began, long now, int action, int[] ids, float[] told, int device,
            int source) {
        ahead.post(() -> {
            Guest guest = guests.get(number);
            if (guest != null) {
                guest.touch(began, now, action, ids, told, device, source);
            }
        });
    }

    /** The system gave the window the keys, which are for the guest a finger is on. */
    void hasKeys() {
        if (touched != null) {
            touched.stand.handOver();
        }
    }

    private final Runnable forget = () -> touched = null;

    /**
     * What a guest hangs from, which passes on what the system only tells of the window: what
     * covers its edges, and as that moves. For as long as it has the keys in the place of the guest
     * it is the field that has them there, or else the system would take the keyboard away.
     */
    private final class Stand extends SurfaceView {
        private final Guest guest;
        private WindowInsets edges;

        Stand(Guest guest) {
            super(activity);
            this.guest = guest;
            setFocusable(true);
            setFocusableInTouchMode(true);
        }

        @Override
        protected void onAttachedToWindow() {
            super.onAttachedToWindow();
            requestApplyInsets();
        }

        void handOver() {
            if (requestFocus()) {
                onFocusChanged(true, View.FOCUS_DOWN, null);
            }
        }

        @Override
        public boolean onCheckIsTextEditor() {
            View field = guest.root.findFocus();
            return field != null && field.onCheckIsTextEditor();
        }

        @Override
        public InputConnection onCreateInputConnection(EditorInfo info) {
            View field = guest.root.findFocus();
            return field == null ? null : field.onCreateInputConnection(info);
        }

        /** Tells the guest what covers it, which may be since it was taken elsewhere. */
        void tellEdges() {
            if (edges != null) {
                guest.root.hear(guest.covered(edges));
            }
        }

        @Override
        public WindowInsets dispatchApplyWindowInsets(WindowInsets window) {
            edges = window;
            tellEdges();
            return window;
        }

        @Override
        public void dispatchWindowInsetsAnimationPrepare(WindowInsetsAnimation goes) {
            guest.root.dispatchWindowInsetsAnimationPrepare(goes);
        }

        @Override
        public WindowInsetsAnimation.Bounds dispatchWindowInsetsAnimationStart(
                WindowInsetsAnimation goes, WindowInsetsAnimation.Bounds bounds) {
            guest.root.dispatchWindowInsetsAnimationStart(goes, bounds);
            return bounds;
        }

        @Override
        public WindowInsets dispatchWindowInsetsAnimationProgress(
                WindowInsets window, List<WindowInsetsAnimation> running) {
            guest.root.dispatchWindowInsetsAnimationProgress(guest.covered(window), running);
            return window;
        }

        @Override
        public void dispatchWindowInsetsAnimationEnd(WindowInsetsAnimation goes) {
            guest.root.dispatchWindowInsetsAnimationEnd(goes);
        }
    }

    private final class Guest implements SurfaceHolder.Callback {
        private final long serial;
        private final Root root;
        private final Stand stand;
        private SurfaceControlViewHost host;
        private boolean closed;
        // What the last frame told, by the thread that draws.
        private int width;
        private int height;
        private final Rect part = new Rect();
        private final Rect place = new Rect();

        Guest(long serial, View view) {
            this.serial = serial;
            root = new Root(view);
            stand = new Stand(this);
            stand.getHolder().setFormat(PixelFormat.TRANSLUCENT);
            stand.getHolder().addCallback(this);
            room.addView(stand, new FrameLayout.LayoutParams(1, 1));
        }

        synchronized void take(int[] facts, int at, SurfaceControl.Transaction moves) {
            boolean resized = width != facts[at + 1] || height != facts[at + 2];
            width = facts[at + 1];
            height = facts[at + 2];
            part.set(facts[at + 3], facts[at + 4], facts[at + 5], facts[at + 6]);
            place.set(facts[at + 7], facts[at + 8], facts[at + 9], facts[at + 10]);
            move(moves);
            if (resized) {
                ahead.post(this::resize);
            }
            ahead.removeCallbacks(settle);
            ahead.postDelayed(settle, REST);
        }

        private boolean shows() {
            return !part.isEmpty() && !place.isEmpty();
        }

        private void move(SurfaceControl.Transaction moves) {
            SurfaceControl surface = stand.getSurfaceControl();
            if (surface != null && surface.isValid()) {
                moves.setVisibility(surface, shows());
                if (shows()) {
                    moves.setGeometry(surface, part, place, 0);
                }
            }
        }

        /** The system puts the surface where the view it hangs from is: back to its place. */
        private synchronized void moveBack() {
            SurfaceControl.Transaction moves = new SurfaceControl.Transaction();
            move(moves);
            moves.apply();
        }

        private final Runnable settle = this::settle;

        /**
         * Lays the view the surface hangs from out where that is, for who asks the system where
         * the guest is: to services it tells that as the view is laid out, and not as it is moved.
         */
        private void settle() {
            synchronized (this) {
                FrameLayout.LayoutParams at = new FrameLayout.LayoutParams(
                        Math.max(width, 1), Math.max(height, 1));
                at.leftMargin = place.left - part.left;
                at.topMargin = place.top - part.top;
                stand.setLayoutParams(at);
                stand.setImportantForAccessibility(shows()
                        ? View.IMPORTANT_FOR_ACCESSIBILITY_AUTO
                        : View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS);
            }
            stand.post(this::moveBack);
            stand.tellEdges();
        }

        /** What covers the guest of what covers the edges of the window. */
        private synchronized WindowInsets covered(WindowInsets window) {
            WindowInsets.Builder own = new WindowInsets.Builder();
            int left = place.left - part.left;
            int top = place.top - part.top;
            for (int edge : EDGES) {
                Insets all = window.getInsets(edge);
                own.setInsets(edge, Insets.of(
                        Math.max(0, all.left - left),
                        Math.max(0, all.top - top),
                        Math.max(0, left + width - room.getWidth() + all.right),
                        Math.max(0, top + height - room.getHeight() + all.bottom)));
                own.setVisible(edge, window.isVisible(edge));
            }
            return own.build();
        }

        private void resize() {
            settle();
            if (host != null) {
                host.relayout(stand.getLayoutParams().width, stand.getLayoutParams().height);
            }
        }

        @Override
        public void surfaceCreated(SurfaceHolder holder) {
            if (closed) {
                return;
            }
            if (host == null) {
                host = new SurfaceControlViewHost(
                        activity, activity.getDisplay(), stand.getHostToken());
                host.setView(root, Math.max(width, 1), Math.max(height, 1));
                root.getViewTreeObserver().registerFrameCommitCallback(
                        () -> AratuActivity.guestDrew(serial));
            }
            stand.setChildSurfacePackage(host.getSurfacePackage());
            moveBack();
        }

        @Override
        public void surfaceChanged(SurfaceHolder holder, int format, int width, int height) {
            moveBack();
        }

        @Override
        public void surfaceDestroyed(SurfaceHolder holder) {}

        void touch(long began, long now, int action, int[] ids, float[] told, int device,
                int source) {
            if (closed || host == null) {
                return;
            }
            ahead.removeCallbacks(forget);
            touched = this;
            if (action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_CANCEL) {
                ahead.postDelayed(forget, KEYS);
            } else if (action == MotionEvent.ACTION_DOWN && activity.hasWindowFocus()) {
                stand.handOver();
            } else if (action == MotionEvent.ACTION_DOWN) {
                root.waitFor(LOSS);
            }
            MotionEvent.PointerProperties[] fingers =
                    new MotionEvent.PointerProperties[ids.length];
            MotionEvent.PointerCoords[] places = new MotionEvent.PointerCoords[ids.length];
            for (int at = 0; at < ids.length; at++) {
                fingers[at] = new MotionEvent.PointerProperties();
                fingers[at].id = ids[at];
                fingers[at].toolType = MotionEvent.TOOL_TYPE_FINGER;
                places[at] = new MotionEvent.PointerCoords();
                synchronized (this) {
                    float across = (float) part.width() / Math.max(place.width(), 1);
                    float down = (float) part.height() / Math.max(place.height(), 1);
                    places[at].x = part.left + (told[4 * at] - place.left) * across;
                    places[at].y = part.top + (told[4 * at + 1] - place.top) * down;
                }
                places[at].pressure = told[4 * at + 2];
                places[at].size = told[4 * at + 3];
            }
            MotionEvent event = MotionEvent.obtain(began, now, action, ids.length, fingers, places,
                    0, 0, 1, 1, device, 0, source, 0);
            root.dispatchTouchEvent(event);
            event.recycle();
        }

        void close() {
            closed = true;
            ahead.removeCallbacks(settle);
            if (touched == this) {
                touched = null;
            }
            room.removeView(stand);
            if (host != null) {
                host.release();
                host = null;
            }
        }

        /**
         * What a guest is in, which gives it the keys as it is touched. What a tap does may bring
         * the keyboard, which only comes to who has them, so the end of one waits for that.
         */
        private final class Root extends FrameLayout {
            private final ArrayDeque<MotionEvent> held = new ArrayDeque<>();
            private final Runnable goOn = this::goOn;
            private boolean waits;
            private WindowInsets covered;

            Root(View view) {
                super(activity);
                addView(view);
            }

            @Override
            public boolean dispatchTouchEvent(MotionEvent event) {
                if (!stand.isFocused()) {
                    stand.requestFocus();
                }
                if (event.getActionMasked() == MotionEvent.ACTION_UP && !hasWindowFocus()) {
                    waitFor(KEYS);
                }
                if (waits) {
                    held.add(MotionEvent.obtain(event));
                    return true;
                }
                return super.dispatchTouchEvent(event);
            }

            void hear(WindowInsets edges) {
                if (!edges.equals(covered)) {
                    covered = edges;
                    super.dispatchApplyWindowInsets(edges);
                }
            }

            /** The system knows of nothing that covers it. */
            @Override
            public WindowInsets dispatchApplyWindowInsets(WindowInsets none) {
                return super.dispatchApplyWindowInsets(covered == null ? none : covered);
            }

            /** Keeps what fingers do from the guest until it is given the keys, or for so long. */
            void waitFor(long most) {
                waits = true;
                removeCallbacks(goOn);
                postDelayed(goOn, most);
            }

            private void goOn() {
                waits = false;
                while (!held.isEmpty()) {
                    MotionEvent next = held.poll();
                    super.dispatchTouchEvent(next);
                    next.recycle();
                }
            }

            @Override
            public void dispatchWindowFocusChanged(boolean has) {
                super.dispatchWindowFocusChanged(has);
                if (has) {
                    post(goOn);
                } else if (waits) {
                    waitFor(KEYS);
                }
            }

            @Override
            public ActionMode startActionModeForChild(
                    View child, ActionMode.Callback callback, int type) {
                View window = activity.getWindow().getDecorView();
                return window.startActionMode(new OverWindow(child, callback), type);
            }
        }

        /** The menu of something selected in a guest, which only the window has room for. */
        private final class OverWindow extends ActionMode.Callback2 {
            private final View child;
            private final ActionMode.Callback own;

            OverWindow(View child, ActionMode.Callback own) {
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
                root.offsetDescendantRectToMyCoords(child, around);
                synchronized (Guest.this) {
                    around.offset(place.left - part.left, place.top - part.top);
                }
            }
        }
    }
}
