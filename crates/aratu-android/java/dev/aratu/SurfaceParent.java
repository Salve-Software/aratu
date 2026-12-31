package dev.aratu;

import android.annotation.TargetApi;
import android.os.Build;
import android.view.AttachedSurfaceControl;
import android.view.Surface;
import android.view.SurfaceControl;
import android.view.View;

/**
 * A surface in the window that has those of the app in it, on Android 13 and 14. The surface of the
 * window itself takes none there.
 */
@TargetApi(Build.VERSION_CODES.TIRAMISU)
final class SurfaceParent {
    private static final int OVER_WINDOW = 1;

    final Surface surface;
    private final SurfaceControl control;

    SurfaceParent() {
        control = new SurfaceControl.Builder().setName("aratu parent").build();
        surface = new Surface(control);
    }

    static boolean isNeeded() {
        return Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU
                && Build.VERSION.SDK_INT < Build.VERSION_CODES.VANILLA_ICE_CREAM;
    }

    void putInto(View window) {
        AttachedSurfaceControl root = window.getRootSurfaceControl();
        SurfaceControl.Transaction move =
                root == null ? null : root.buildReparentTransaction(control);
        if (move != null) {
            move.setLayer(control, OVER_WINDOW).setVisibility(control, true).apply();
        }
    }

    void release() {
        surface.release();
        control.release();
    }
}
