package dev.aratu;

import android.accessibilityservice.AccessibilityServiceInfo;
import android.app.Activity;
import android.graphics.Rect;
import android.graphics.Region;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;
import android.view.AttachedSurfaceControl;
import android.view.SurfaceControl;
import android.view.View;
import android.view.ViewGroup;
import android.view.accessibility.AccessibilityManager;
import android.widget.FrameLayout;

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
    static final int FACTS = 11;
    /** How long a guest that left stays under the window, for no frame to have a hole over it. */
    private static final long FAREWELL = 200;

    final Activity activity;
    /** What the guests hang in, under all else and as large as the window. */
    final FrameLayout room;
    final Handler ahead = Handler.createAsync(Looper.getMainLooper());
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
    private final Runnable forget = () -> touched = null;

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
        leave(guests.put(number, new Guest(this, serial, view)));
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

    /** A finger is on a guest, or was until now. */
    void touches(Guest guest, boolean leaves) {
        ahead.removeCallbacks(forget);
        touched = guest;
        if (leaves) {
            ahead.postDelayed(forget, GuestRoot.KEYS);
        }
    }

    void forget(Guest gone) {
        if (touched == gone) {
            touched = null;
        }
    }

    /** The system gave the window the keys, which are for the guest a finger is on. */
    void hasKeys() {
        if (touched != null) {
            touched.stand.handOver();
        }
    }
}
