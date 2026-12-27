package dev.aratu;

import android.app.Activity;
import android.app.Application.ActivityLifecycleCallbacks;
import android.content.ComponentCallbacks2;
import android.content.Context;
import android.content.res.Configuration;
import android.os.Bundle;

/** Tells native code of the life of an activity, and of the memory of the system. */
final class ActivityWatcher implements ActivityLifecycleCallbacks, ComponentCallbacks2 {
    static final String SAVED_STATE = "dev.aratu.state";

    private final AratuDelegate delegate;
    private final Native app;
    private final NativeViews nativeViews;

    private ActivityWatcher(AratuDelegate delegate, Native app, NativeViews nativeViews) {
        this.delegate = delegate;
        this.app = app;
        this.nativeViews = nativeViews;
    }

    static void watch(
            Activity activity, AratuDelegate delegate, Native app, NativeViews nativeViews) {
        ActivityWatcher watcher = new ActivityWatcher(delegate, app, nativeViews);
        activity.registerActivityLifecycleCallbacks(watcher);
        activity.getApplicationContext().registerComponentCallbacks(watcher);
    }

    @Override
    public void onActivityCreated(Activity activity, Bundle state) {}

    @Override
    public void onActivityStarted(Activity activity) {
        nativeViews.onAppVisibilityChanged(true);
        delegate.reportConfiguration();
        app.started();
    }

    @Override
    public void onActivityResumed(Activity activity) {
        delegate.restartReplacedApp();
        app.resumed();
    }

    @Override
    public void onActivityPaused(Activity activity) {
        app.paused();
    }

    @Override
    public void onActivityStopped(Activity activity) {
        nativeViews.onAppVisibilityChanged(false);
        app.stopped();
    }

    @Override
    public void onActivitySaveInstanceState(Activity activity, Bundle state) {
        state.putByteArray(SAVED_STATE, app.saveState());
        delegate.saveRequests(state);
    }

    @Override
    public void onActivityDestroyed(Activity activity) {
        Context context = activity.getApplicationContext();
        context.unregisterComponentCallbacks(this);
        delegate.forgetPreferences();
        app.destroyed();
        AratuDelegate.forget(activity);
    }

    @Override
    public void onTrimMemory(int level) {
        if (level >= TRIM_MEMORY_RUNNING_LOW) {
            app.memoryLow();
        }
    }

    @Override
    @SuppressWarnings("deprecation")
    public void onLowMemory() {
        app.memoryLow();
    }

    // An activity with a theme of its own does not change when that of the system does.
    @Override
    public void onConfigurationChanged(Configuration ofTheApplication) {
        delegate.reportConfiguration();
    }
}
