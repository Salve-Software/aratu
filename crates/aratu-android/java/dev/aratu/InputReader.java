package dev.aratu;

import android.annotation.SuppressLint;
import android.os.Build;
import android.view.InputDevice;
import android.view.KeyCharacterMap;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.View;

/** Gives native code the touches, the wheel and the keys that no view has taken. */
final class InputReader implements View.OnTouchListener, View.OnGenericMotionListener,
        View.OnUnhandledKeyEventListener {
    private static final long NANOS_PER_MILLI = 1_000_000;
    private static final int VALUES_NOW = 4;
    private static final int VALUES_BEFORE = 2;

    private final Native app;
    private int accent;
    private boolean canGoBack;

    InputReader(Native app) {
        this.app = app;
    }

    void listenTo(View view) {
        view.setOnTouchListener(this);
        view.setOnGenericMotionListener(this);
        view.addOnUnhandledKeyEventListener(this);
    }

    void setCanGoBack(boolean canGoBack) {
        this.canGoBack = canGoBack;
    }

    @Override
    @SuppressLint("ClickableViewAccessibility")
    public boolean onTouch(View view, MotionEvent event) {
        int fingers = event.getPointerCount();
        int samples = event.getHistorySize();
        int[] ids = new int[fingers];
        long[] times = new long[1 + samples];
        float[] values = new float[fingers * (VALUES_NOW + samples * VALUES_BEFORE)];
        int at = 0;
        times[0] = nanosOf(event);
        for (int finger = 0; finger < fingers; finger++) {
            ids[finger] = event.getPointerId(finger);
            values[at++] = event.getX(finger);
            values[at++] = event.getY(finger);
            values[at++] = event.getPressure(finger);
            values[at++] = event.getSize(finger);
        }
        for (int sample = 0; sample < samples; sample++) {
            times[1 + sample] = nanosBefore(event, sample);
            for (int finger = 0; finger < fingers; finger++) {
                values[at++] = event.getHistoricalX(finger, sample);
                values[at++] = event.getHistoricalY(finger, sample);
            }
        }
        app.touched(event.getAction(), event.getDeviceId(), event.getSource(),
                event.getDownTime(), ids, times, values);
        return true;
    }

    // Before Android 14 an app only gets whole milliseconds.
    private static long nanosOf(MotionEvent event) {
        return Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE
                ? event.getEventTimeNanos()
                : event.getEventTime() * NANOS_PER_MILLI;
    }

    private static long nanosBefore(MotionEvent event, int sample) {
        return Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE
                ? event.getHistoricalEventTimeNanos(sample)
                : event.getHistoricalEventTime(sample) * NANOS_PER_MILLI;
    }

    @Override
    public boolean onGenericMotion(View view, MotionEvent event) {
        if (isWheel(event)) {
            turnWheel(app, event, event.getX(), event.getY());
        }
        return isWheel(event);
    }

    static boolean isWheel(MotionEvent event) {
        return event.getActionMasked() == MotionEvent.ACTION_SCROLL
                && event.isFromSource(InputDevice.SOURCE_CLASS_POINTER);
    }

    static void turnWheel(Native app, MotionEvent event, float x, float y) {
        app.wheelTurned(x, y, event.getAxisValue(MotionEvent.AXIS_HSCROLL),
                event.getAxisValue(MotionEvent.AXIS_VSCROLL), nanosOf(event));
    }

    @Override
    public boolean onUnhandledKeyEvent(View view, KeyEvent event) {
        int code = event.getKeyCode();
        if (code == KeyEvent.KEYCODE_BACK) {
            return event.getAction() == KeyEvent.ACTION_UP && !event.isCanceled()
                    ? goBack()
                    : canGoBack;
        }
        boolean isNamed = isNamed(code);
        int typed = isNamed ? 0 : event.getUnicodeChar(
                event.isCtrlPressed() ? 0 : event.getMetaState());
        if (!isNamed && typed == 0) {
            return false;
        }
        if (event.getAction() == KeyEvent.ACTION_DOWN) {
            press(event, typed);
        }
        return true;
    }

    boolean goBack() {
        if (canGoBack) {
            app.backInvoked();
        }
        return canGoBack;
    }

    private void press(KeyEvent event, int typed) {
        if ((typed & KeyCharacterMap.COMBINING_ACCENT) != 0) {
            accent = typed & KeyCharacterMap.COMBINING_ACCENT_MASK;
            return;
        }
        int accented = KeyEvent.getDeadChar(accent, typed);
        accent = 0;
        app.keyPressed(event.getKeyCode(), accented == 0 ? typed : accented,
                event.isShiftPressed(), event.isAltPressed(), event.isCtrlPressed());
    }

    // The keys that native code knows by their codes, and not by a character.
    private static boolean isNamed(int code) {
        switch (code) {
            case KeyEvent.KEYCODE_DEL:
            case KeyEvent.KEYCODE_FORWARD_DEL:
            case KeyEvent.KEYCODE_DPAD_LEFT:
            case KeyEvent.KEYCODE_DPAD_RIGHT:
            case KeyEvent.KEYCODE_DPAD_UP:
            case KeyEvent.KEYCODE_DPAD_DOWN:
            case KeyEvent.KEYCODE_MOVE_HOME:
            case KeyEvent.KEYCODE_MOVE_END:
            case KeyEvent.KEYCODE_ENTER:
            case KeyEvent.KEYCODE_NUMPAD_ENTER:
            case KeyEvent.KEYCODE_ESCAPE:
            case KeyEvent.KEYCODE_TAB:
                return true;
            default:
                return false;
        }
    }
}
