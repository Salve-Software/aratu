package dev.aratu;

import android.accessibilityservice.AccessibilityServiceInfo;
import android.annotation.TargetApi;
import android.app.Activity;
import android.content.res.Configuration;
import android.graphics.Rect;
import android.graphics.Region;
import android.os.Build;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.view.AttachedSurfaceControl;
import android.view.InputDevice;
import android.view.MotionEvent;
import android.view.SurfaceControl;
import android.view.View;
import android.view.ViewGroup;
import android.view.accessibility.AccessibilityManager;
import android.view.accessibility.AccessibilityManager.AccessibilityStateChangeListener;
import android.widget.FrameLayout;

import java.util.ArrayList;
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
    private static final int SURROUNDINGS_SIZE = 8;
    private static final long REMOVAL_DELAY_MILLIS = 200;

    final Activity activity;
    final Native app;
    final FrameLayout container;
    final Handler asyncHandler = Handler.createAsync(Looper.getMainLooper());
    final PopupWindows popups;
    private final Runnable onConfigurationChanged;
    private final Map<Integer, NativeViewHost> hosts = new ConcurrentHashMap<>();
    private final AccessibilityManager accessibility;
    private final AccessibilityStateChangeListener listener = enabled -> updateTouchableRegion();
    private final Runnable clearTouched = () -> touched = null;
    private volatile int[] placements = {};
    private int[] surroundings = {};
    private NativeViewHost touched;
    private boolean isEditing;

    NativeViews(Activity activity, Native app, Runnable onConfigurationChanged) {
        this.activity = activity;
        this.app = app;
        this.onConfigurationChanged = onConfigurationChanged;
        popups = new PopupWindows(this);
        accessibility = activity.getSystemService(AccessibilityManager.class);
        accessibility.addAccessibilityStateChangeListener(listener);
        container = new Container(activity);
        ViewGroup content = activity.findViewById(android.R.id.content);
        content.addView(container, 0, new ViewGroup.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
    }

    private final class Container extends FrameLayout {
        Container(Activity activity) {
            super(activity);
        }

        @Override
        protected void onAttachedToWindow() {
            super.onAttachedToWindow();
            holdTouchesUntilRefresh(false);
        }

        @Override
        protected void onDetachedFromWindow() {
            accessibility.removeAccessibilityStateChangeListener(listener);
            super.onDetachedFromWindow();
        }

        @Override
        public void onWindowFocusChanged(boolean hasFocus) {
            super.onWindowFocusChanged(hasFocus);
            if (hasFocus) {
                returnFocusToTouchedView();
            }
        }

        @Override
        protected void onConfigurationChanged(Configuration now) {
            super.onConfigurationChanged(now);
            onConfigurationChanged.run();
        }
    }

    void add(int number, long serial, View view, int colorUnder) {
        NativeViewHost host = new NativeViewHost(this, number, serial, view);
        host.setSurroundings(colorUnder, 0);
        closeAfterItsLastFrame(hosts.put(number, host));
        place(placements);
    }

    void remove(int number) {
        closeAfterItsLastFrame(hosts.remove(number));
    }

    void removeAll() {
        for (Integer number : new ArrayList<>(hosts.keySet())) {
            remove(number);
        }
    }

    NativeViewHost hostOf(IBinder window) {
        for (NativeViewHost host : hosts.values()) {
            if (window != null && window == host.root.getWindowToken()) {
                return host;
            }
        }
        return null;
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

    void setSurroundings(int[] surroundings) {
        this.surroundings = surroundings;
        int at = 0;
        while (at < surroundings.length) {
            NativeViewHost host = hosts.get(surroundings[at]);
            if (host != null) {
                host.setSurroundings(surroundings[at + 1], surroundings[at + 2]);
            }
            at += SURROUNDINGS_SIZE + 4 * surroundings[at + 3];
        }
        updateTouchableRegion();
    }

    // The system would take the keyboard from a field of the app for any touch on another window.
    void setEditing(boolean isEditing) {
        this.isEditing = isEditing;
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
        boolean coversWindow = isEditing || openings.isEmpty() || hasAssistiveTechnology();
        window.setTouchableRegion(coversWindow ? null : touchable);
    }

    private Region touchOpeningRegion() {
        Region all = new Region();
        int at = 0;
        while (at < surroundings.length) {
            int excluded = surroundings[at + 3];
            Region opening = new Region(rectAt(surroundings, at + 4));
            at += SURROUNDINGS_SIZE;
            for (int index = 0; index < excluded; index++) {
                opening.op(rectAt(surroundings, at), Region.Op.DIFFERENCE);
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
    @TargetApi(Build.VERSION_CODES.S)
    private boolean hasAssistiveTechnology() {
        List<AccessibilityServiceInfo> services = accessibility.getEnabledAccessibilityServiceList(
                AccessibilityServiceInfo.FEEDBACK_ALL_MASK);
        boolean isUiTest = services.isEmpty();
        return accessibility.isEnabled()
                && (isUiTest
                        || services.stream().anyMatch(
                                AccessibilityServiceInfo::isAccessibilityTool));
    }

    void holdTouchesUntilRefresh(boolean isHolding) {
        container.requestUnbufferedDispatch(isHolding
                ? InputDevice.SOURCE_CLASS_NONE
                : InputDevice.SOURCE_CLASS_POINTER);
    }

    void touch(int number, long downTime, long eventTime, int action, int[] pointerIds,
            float[] pointerCoords, int device, int source) {
        asyncHandler.post(() -> {
            if (action == MotionEvent.ACTION_DOWN) {
                holdTouchesUntilRefresh(true);
            } else if (action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_CANCEL) {
                holdTouchesUntilRefresh(false);
            }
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

    void dispatchConfiguration() {
        Configuration configuration = activity.getResources().getConfiguration();
        for (NativeViewHost host : hosts.values()) {
            host.root.dispatchConfigurationChanged(configuration);
        }
    }

    void onAppVisibilityChanged(boolean isVisible) {
        for (NativeViewHost host : hosts.values()) {
            host.root.dispatchWindowVisibilityChanged(isVisible ? View.VISIBLE : View.GONE);
        }
    }

    void tellField() {
        for (NativeViewHost host : hosts.values()) {
            host.tellField();
        }
    }

    private void returnFocusToTouchedView() {
        if (touched != null && touched.surfaceView.isFocused()) {
            touched.surfaceView.takeFocus();
        }
    }
}
