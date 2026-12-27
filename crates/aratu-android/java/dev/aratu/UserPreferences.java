package dev.aratu;

import android.animation.ValueAnimator;
import android.app.Activity;
import android.app.UiModeManager;
import android.app.UiModeManager.ContrastChangeListener;
import android.content.ContentResolver;
import android.content.res.Configuration;
import android.database.ContentObserver;
import android.os.Build;
import android.os.Handler;
import android.provider.Settings;
import android.view.accessibility.AccessibilityManager;
import android.view.accessibility.AccessibilityManager.HighContrastTextStateChangeListener;

/**
 * What the user set for all apps and no {@link Configuration} tells: that animations are removed, and
 * more contrast. It calls back when one of them changes. The system may be late to tell an app that is
 * out of sight, so its activity reads them again as it starts.
 *
 * <p>Another process has them, and no app waits for it to show its first frame: until
 * {@link #listen} this knows of the animations only.
 */
final class UserPreferences {
    private static final String[] ANIMATION_SCALES = {
        Settings.Global.ANIMATOR_DURATION_SCALE, Settings.Global.TRANSITION_ANIMATION_SCALE,
    };

    private final Activity activity;
    private final Handler handler;
    private final Runnable onChanged;
    private ContentObserver animations;
    private UiModeManager modes;
    private AccessibilityManager accessibility;
    private ContrastChangeListener contrast;
    private HighContrastTextStateChangeListener highContrastText;
    private boolean isClosed;

    UserPreferences(Activity activity, Handler handler, Runnable onChanged) {
        this.activity = activity;
        this.handler = handler;
        this.onChanged = onChanged;
    }

    void listen() {
        if (isClosed || animations != null) {
            return;
        }
        animations = new ContentObserver(handler) {
            @Override
            public void onChange(boolean isOwn) {
                onChanged.run();
            }
        };
        ContentResolver resolver = activity.getContentResolver();
        for (String scale : ANIMATION_SCALES) {
            resolver.registerContentObserver(Settings.Global.getUriFor(scale), false, animations);
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            modes = activity.getSystemService(UiModeManager.class);
            contrast = now -> onChanged.run();
            modes.addContrastChangeListener(handler::post, contrast);
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.BAKLAVA) {
            accessibility = activity.getSystemService(AccessibilityManager.class);
            highContrastText = isEnabled -> onChanged.run();
            accessibility.addHighContrastTextStateChangeListener(handler::post, highContrastText);
        }
        onChanged.run();
    }

    void close() {
        isClosed = true;
        if (animations != null) {
            activity.getContentResolver().unregisterContentObserver(animations);
        }
        if (modes != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            modes.removeContrastChangeListener(contrast);
        }
        if (accessibility != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.BAKLAVA) {
            accessibility.removeHighContrastTextStateChangeListener(highContrastText);
        }
    }

    boolean removesAnimations() {
        if (animations == null) {
            return !ValueAnimator.areAnimatorsEnabled();
        }
        for (String scale : ANIMATION_SCALES) {
            if (Settings.Global.getFloat(activity.getContentResolver(), scale, 1) == 0) {
                return true;
            }
        }
        return false;
    }

    boolean hasMoreContrast() {
        boolean isStrong = modes != null
                && Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE
                && modes.getContrast() > 0;
        return isStrong || accessibility != null
                && Build.VERSION.SDK_INT >= Build.VERSION_CODES.BAKLAVA
                && accessibility.isHighContrastTextEnabled();
    }

    static int addedWeight(Configuration configuration) {
        int added = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S
                ? configuration.fontWeightAdjustment : 0;
        return added == Configuration.FONT_WEIGHT_ADJUSTMENT_UNDEFINED ? 0 : added;
    }
}
