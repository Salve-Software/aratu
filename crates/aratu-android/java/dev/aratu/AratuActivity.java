package dev.aratu;

import android.app.NativeActivity;
import android.content.Intent;
import android.os.Bundle;
import android.view.SurfaceHolder;

import java.util.function.Consumer;

/** The activity of an app that needs no other: it passes its calls on to an {@link AratuDelegate}. */
public final class AratuActivity extends NativeActivity {
    private AratuDelegate delegate;

    @Override
    protected void onCreate(Bundle state) {
        delegate = new AratuDelegate(this);
        delegate.readIntent(state);
        super.onCreate(state);
        delegate.onCreate(state);
    }

    @Override
    protected void onStart() {
        super.onStart();
        delegate.onStart();
    }

    @Override
    protected void onStop() {
        delegate.onStop();
        super.onStop();
    }

    @Override
    protected void onDestroy() {
        super.onDestroy();
        delegate.onDestroy();
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        delegate.onNewIntent(intent);
    }

    /** Gives the links with this scheme to the consumer instead of the app, until it is null. */
    public void interceptLinks(String scheme, Consumer<String> onLink) {
        delegate.interceptLinks(scheme, onLink);
    }

    /** Starts an activity. The result is null if it was cancelled. */
    public void startForResult(Intent intent, Consumer<Intent> onResult) {
        delegate.startForResult(intent, onResult);
    }

    /** Asks for the permissions that are missing, and tells whether all of them are given. */
    public void requestPermissions(String[] names, Consumer<Boolean> onAnswer) {
        delegate.requestPermissions(names, onAnswer);
    }

    @Override
    protected void onActivityResult(int code, int result, Intent data) {
        super.onActivityResult(code, result, data);
        delegate.onActivityResult(code, result, data);
    }

    @Override
    public void onRequestPermissionsResult(int code, String[] names, int[] answers) {
        super.onRequestPermissionsResult(code, names, answers);
        delegate.onRequestPermissionsResult(code, names, answers);
    }

    @Override
    public void onWindowFocusChanged(boolean hasFocus) {
        super.onWindowFocusChanged(hasFocus);
        delegate.onWindowFocusChanged(hasFocus);
    }

    @Override
    public void onTrimMemory(int level) {
        super.onTrimMemory(level);
        delegate.onTrimMemory(level);
    }

    @Override
    public void surfaceCreated(SurfaceHolder holder) {
        delegate.surfaceCreated();
        super.surfaceCreated(holder);
    }

    @Override
    public void surfaceRedrawNeededAsync(SurfaceHolder holder, Runnable finished) {
        surfaceRedrawNeeded(holder);
        delegate.surfaceRedrawn(finished);
    }
}
