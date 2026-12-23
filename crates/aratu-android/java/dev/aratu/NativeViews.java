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
import android.view.accessibility.AccessibilityManager.AccessibilityStateChangeListener;
import android.widget.FrameLayout;

import java.util.List;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;

/**
 * The native views under the window, seen through holes in the frames of native code. The surface
 * of each view moves together with the frame that moves its hole.
 *
 * <p>From Android 13 on, touches go straight to a view that nothing covers. Native code passes on
 * the others, and the view then gets the keys too.
 */
final class NativeViews {
    static final int PLACEMENT_SIZE = 11;
    private static final int OPENING_SIZE = 7;
    private static final long REMOVAL_DELAY_MILLIS = 200;

    final Activity activity;
    final FrameLayout container;
    final Handler asyncHandler = Handler.createAsync(Looper.getMainLooper());
    private final Map<Integer, NativeViewHost> hosts = new ConcurrentHashMap<>();
    private final AccessibilityManager accessibility;
    private final AccessibilityStateChangeListener listener = enabled -> updateTouchableRegion();
    private final Runnable clearTouched = () -> touched = null;
    private volatile int[] placements = {};
    private int[] touchOpenings = {};
    private NativeViewHost touched;

    NativeViews(Activity activity) {
        this.activity = activity;
        accessibility = activity.getSystemService(AccessibilityManager.class);
        accessibility.addAccessibilityStateChangeListener(listener);
        container = new FrameLayout(activity) {
            @Override
            protected void onDetachedFromWindow() {
                accessibility.removeAccessibilityStateChangeListener(listener);
                super.onDetachedFromWindow();
            }
        };
        ViewGroup content = activity.findViewById(android.R.id.content);
        content.addView(container, 0, new ViewGroup.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
    }

    void add(int number, long serial, View view) {
        closeAfterItsLastFrame(hosts.put(number, new NativeViewHost(this, serial, view)));
        place(placements);
    }

    void remove(int number) {
        closeAfterItsLastFrame(hosts.remove(number));
    }

    private void closeAfterItsLastFrame(NativeViewHost host) {
        if (host != null) {
            asyncHandler.postDelayed(host::close, REMOVAL_DELAY_MILLIS);
        }
    }

    void place(int[] placements) {
        this.placements = placements;
        SurfaceControl.Transaction transaction = new SurfaceControl.Transaction();
        for (int at = 0; at + PLACEMENT_SIZE <= placements.length; at += PLACEMENT_SIZE) {
            NativeViewHost host = hosts.get(placements[at]);
            if (host != null) {
                host.place(placements, at, transaction);
            }
        }
        transaction.apply();
    }

    void setTouchOpenings(int[] openings) {
        touchOpenings = openings;
        int at = 0;
        while (at < openings.length) {
            NativeViewHost host = hosts.get(openings[at]);
            if (host != null) {
                host.setAppDrags(openings[at + 1]);
            }
            at += OPENING_SIZE + 4 * openings[at + 2];
        }
        updateTouchableRegion();
    }

    private void updateTouchableRegion() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) {
            return;
        }
        AttachedSurfaceControl window = container.getRootSurfaceControl();
        if (window == null) {
            return;
        }
        Region openings = touchOpeningRegion();
        Region touchable = new Region(0, 0, Short.MAX_VALUE, Short.MAX_VALUE);
        touchable.op(openings, Region.Op.DIFFERENCE);
        boolean coversWindow = openings.isEmpty() || hasAssistiveTechnology();
        window.setTouchableRegion(coversWindow ? null : touchable);
    }

    private Region touchOpeningRegion() {
        Region all = new Region();
        int at = 0;
        while (at < touchOpenings.length) {
            int excluded = touchOpenings[at + 2];
            Region opening = new Region(rectAt(touchOpenings, at + 3));
            at += OPENING_SIZE;
            for (int index = 0; index < excluded; index++) {
                opening.op(rectAt(touchOpenings, at), Region.Op.DIFFERENCE);
                at += 4;
            }
            all.op(opening, Region.Op.UNION);
        }
        return all;
    }

    private static Rect rectAt(int[] data, int at) {
        return new Rect(data[at], data[at + 1], data[at + 2], data[at + 3]);
    }

    // An assistive technology cannot see what is outside of the touchable region.
    private boolean hasAssistiveTechnology() {
        List<AccessibilityServiceInfo> services = accessibility.getEnabledAccessibilityServiceList(
                AccessibilityServiceInfo.FEEDBACK_ALL_MASK);
        boolean isUiTest = services.isEmpty();
        return accessibility.isEnabled()
                && (isUiTest
                        || services.stream().anyMatch(
                                AccessibilityServiceInfo::isAccessibilityTool));
    }

    void touch(int number, long downTime, long eventTime, int action, int[] pointerIds,
            float[] pointerCoords, int device, int source) {
        asyncHandler.post(() -> {
            NativeViewHost host = hosts.get(number);
            if (host != null) {
                host.touch(downTime, eventTime, action, pointerIds, pointerCoords, device, source);
            }
        });
    }

    void onTouched(NativeViewHost host, boolean isLastEvent) {
        asyncHandler.removeCallbacks(clearTouched);
        touched = host;
        if (isLastEvent) {
            asyncHandler.postDelayed(clearTouched, NativeViewRoot.FOCUS_TIMEOUT_MILLIS);
        }
    }

    void onClosed(NativeViewHost host) {
        if (touched == host) {
            touched = null;
        }
    }

    void onAppVisibilityChanged(boolean isVisible) {
        for (NativeViewHost host : hosts.values()) {
            host.root.dispatchWindowVisibilityChanged(isVisible ? View.VISIBLE : View.GONE);
        }
    }

    // A touch on the window also gives it the focus, which belongs to the view that was touched.
    void onWindowFocused() {
        if (touched != null) {
            touched.surfaceView.takeFocus();
        }
    }
}
