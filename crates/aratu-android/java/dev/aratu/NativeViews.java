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
 * <p>The window leaves the touches on a native view to it where nothing is over it, from 33: a touch on
 * the window has the system give that the keys, whoever has them under it. Any other is handed
 * over, and the keys after it.
 */
final class NativeViews {
    /** Numbers told of each native view in a frame: which, its size, what of it shows, and where to. */
    static final int FACTS = 11;
    /** How long a native view that left stays under the window, for no frame to have a hole over it. */
    private static final long FAREWELL = 200;

    final Activity activity;
    /** What the native views hang in, under all else and as large as the window. */
    final FrameLayout room;
    final Handler ahead = Handler.createAsync(Looper.getMainLooper());
    private final Map<Integer, NativeViewHost> hosts = new ConcurrentHashMap<>();
    private final AccessibilityManager services;
    private final AccessibilityManager.AccessibilityStateChangeListener listener =
            on -> open(this.open);
    /** What was told last, for a native view that comes once a frame has a place for it. */
    private volatile int[] last = {};
    /** What of the window is left to native views, as it was told last. */
    private int[] open = {};
    /** The native view a touch on the window was handed to last, until the keys are its again. */
    private NativeViewHost touched;
    private final Runnable forget = () -> touched = null;

    NativeViews(Activity activity) {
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
     * Leaves touches to native views in parts of the window: for each, how many rectangles are not in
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

    /** Has a view be the native view of a number from now on. */
    void bring(int number, long serial, View view) {
        leave(hosts.put(number, new NativeViewHost(this, serial, view)));
        place(last);
    }

    void leave(int number) {
        leave(hosts.remove(number));
    }

    private void leave(NativeViewHost gone) {
        if (gone != null) {
            ahead.postDelayed(gone::close, FAREWELL);
        }
    }

    /** Puts the native views where a frame has them, from the thread that shows it. */
    void place(int[] facts) {
        last = facts;
        SurfaceControl.Transaction moves = new SurfaceControl.Transaction();
        for (int at = 0; at + FACTS <= facts.length; at += FACTS) {
            NativeViewHost host = hosts.get(facts[at]);
            if (host != null) {
                host.take(facts, at, moves);
            }
        }
        moves.apply();
    }

    /** Hands a native view what a finger does, told in pixels of the window. */
    void touch(int number, long began, long now, int action, int[] ids, float[] told, int device,
            int source) {
        ahead.post(() -> {
            NativeViewHost host = hosts.get(number);
            if (host != null) {
                host.touch(began, now, action, ids, told, device, source);
            }
        });
    }

    /** A finger is on a native view, or was until now. */
    void touches(NativeViewHost host, boolean leaves) {
        ahead.removeCallbacks(forget);
        touched = host;
        if (leaves) {
            ahead.postDelayed(forget, NativeViewRoot.KEYS);
        }
    }

    void forget(NativeViewHost gone) {
        if (touched == gone) {
            touched = null;
        }
    }

    /** The system gave the window the keys, which are for the native view a finger is on. */
    void hasKeys() {
        if (touched != null) {
            touched.stand.handOver();
        }
    }
}
