package dev.hand;

import android.accessibilityservice.AccessibilityService;
import android.accessibilityservice.AccessibilityServiceInfo;
import android.app.Instrumentation;
import android.app.UiAutomation;
import android.content.Intent;
import android.graphics.Bitmap;
import android.graphics.Rect;
import android.os.Bundle;
import android.os.ParcelFileDescriptor;
import android.os.SystemClock;
import android.util.Base64;
import android.view.InputDevice;
import android.view.KeyCharacterMap;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityWindowInfo;

import java.io.BufferedReader;
import java.io.ByteArrayOutputStream;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.io.OutputStream;
import java.net.InetAddress;
import java.net.ServerSocket;
import java.net.Socket;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;
import java.util.Scanner;

/** Uses any app as a person does, by commands of one line over a socket, and tells what is on the screen. */
public final class Hand extends Instrumentation {
    private static final int PORT = 9127;
    private UiAutomation ui;
    private List<AccessibilityNodeInfo> shown = new ArrayList<>();

    @Override
    public void onCreate(Bundle arguments) {
        super.onCreate(arguments);
        start();
    }

    @Override
    public void onStart() {
        ui = getUiAutomation();
        AccessibilityServiceInfo service = ui.getServiceInfo();
        service.flags |= AccessibilityServiceInfo.FLAG_RETRIEVE_INTERACTIVE_WINDOWS
                | AccessibilityServiceInfo.FLAG_INCLUDE_NOT_IMPORTANT_VIEWS;
        ui.setServiceInfo(service);
        try (ServerSocket door = new ServerSocket(PORT, 1, InetAddress.getByName("127.0.0.1"))) {
            while (true) {
                try (Socket asked = door.accept()) {
                    BufferedReader in = new BufferedReader(new InputStreamReader(asked.getInputStream(), StandardCharsets.UTF_8));
                    String line = in.readLine();
                    String answer;
                    try {
                        answer = line == null ? "" : obey(line);
                    } catch (RuntimeException | Error | java.io.IOException wrong) {
                        answer = "FAILED: " + wrong;
                    }
                    OutputStream out = asked.getOutputStream();
                    out.write(answer.getBytes(StandardCharsets.UTF_8));
                    out.flush();
                    if ("end".equals(line)) {
                        break;
                    }
                } catch (java.io.IOException gone) {
                    continue;
                }
            }
        } catch (java.io.IOException failed) {
            throw new AssertionError(failed);
        }
        finish(0, new Bundle());
    }

    private String obey(String line) throws java.io.IOException {
        String[] parts = line.split("\t", -1);
        switch (parts[0]) {
            case "end":
            case "ping":
                return "ok";
            case "open": {
                Intent intent = getContext().getPackageManager().getLaunchIntentForPackage(parts[1]);
                if (intent == null) {
                    return "FAILED: there is no " + parts[1];
                }
                getContext().startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
                return "ok";
            }
            case "screen":
                return screen();
            case "tap": {
                Rect at = boundsOf(shown.get(Integer.parseInt(parts[1])));
                press(at.exactCenterX(), at.exactCenterY(), 60);
                return "ok";
            }
            case "tapat":
                press(px(parts[1]), px(parts[2]), 60);
                return "ok";
            case "hold": {
                Rect at = boundsOf(shown.get(Integer.parseInt(parts[1])));
                press(at.exactCenterX(), at.exactCenterY(), 900);
                return "ok";
            }
            case "swipe":
                swipe(px(parts[1]), px(parts[2]), px(parts[3]), px(parts[4]), Integer.parseInt(parts[5]));
                return "ok";
            case "type":
                return type(parts[1]);
            case "write": {
                Bundle written = new Bundle();
                written.putCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE, parts[2]);
                return shown.get(Integer.parseInt(parts[1])).performAction(AccessibilityNodeInfo.ACTION_SET_TEXT, written) ? "ok" : "FAILED: it takes no text";
            }
            case "key":
                key(Integer.parseInt(parts[1]));
                return "ok";
            case "back":
                return ui.performGlobalAction(AccessibilityService.GLOBAL_ACTION_BACK) ? "ok" : "FAILED";
            case "home":
                return ui.performGlobalAction(AccessibilityService.GLOBAL_ACTION_HOME) ? "ok" : "FAILED";
            case "shade":
                return ui.performGlobalAction(AccessibilityService.GLOBAL_ACTION_NOTIFICATIONS) ? "ok" : "FAILED";
            case "shell":
                return shell(parts[1]);
            case "picture":
                return picture(Integer.parseInt(parts[1]));
            case "moments": {
                Rect at = boundsOf(shown.get(Integer.parseInt(parts[1])));
                return moments(at, Integer.parseInt(parts[2]), Integer.parseInt(parts[3]), Integer.parseInt(parts[4]));
            }
            default:
                return "FAILED: no such command";
        }
    }

    private float px(String points) {
        return Float.parseFloat(points) * getContext().getResources().getDisplayMetrics().density;
    }

    private int dp(int pixels) {
        return Math.round(pixels / getContext().getResources().getDisplayMetrics().density);
    }

    private static Rect boundsOf(AccessibilityNodeInfo node) {
        node.refresh();
        Rect bounds = new Rect();
        node.getBoundsInScreen(bounds);
        return bounds;
    }

    private String screen() {
        shown = new ArrayList<>();
        StringBuilder told = new StringBuilder();
        for (AccessibilityWindowInfo window : ui.getWindows()) {
            Rect at = new Rect();
            window.getBoundsInScreen(at);
            AccessibilityNodeInfo root = window.getRoot();
            if (window.getType() == AccessibilityWindowInfo.TYPE_INPUT_METHOD) {
                told.append("the keyboard, from y=").append(dp(at.top)).append(" to ").append(dp(at.bottom)).append('\n');
                continue;
            }
            if (root == null || "com.android.systemui".contentEquals(String.valueOf(root.getPackageName())) && window.getType() == AccessibilityWindowInfo.TYPE_SYSTEM && at.height() < 400) {
                continue;
            }
            told.append("window of ").append(root.getPackageName()).append(", ").append(dp(at.width())).append(" x ").append(dp(at.height())).append('\n');
            tell(root, 0, told);
        }
        return told.toString();
    }

    private void tell(AccessibilityNodeInfo node, int depth, StringBuilder told) {
        if (!node.isVisibleToUser()) {
            return;
        }
        String text = node.getText() == null ? "" : node.getText().toString();
        String name = node.getContentDescription() == null ? "" : node.getContentDescription().toString();
        String state = node.getStateDescription() == null ? "" : node.getStateDescription().toString();
        boolean says = !text.isEmpty() || !name.isEmpty() || !state.isEmpty();
        if (says || node.isClickable() || node.isEditable() || node.isScrollable() || node.isCheckable()) {
            Rect at = new Rect();
            node.getBoundsInScreen(at);
            String kind = String.valueOf(node.getClassName());
            told.append('[').append(shown.size()).append("] ").append(kind.substring(kind.lastIndexOf('.') + 1));
            if (!text.isEmpty()) told.append(" \"").append(text.replace("\n", " / ")).append('"');
            if (!name.isEmpty()) told.append(" named \"").append(name.replace("\n", " / ")).append('"');
            if (!state.isEmpty()) told.append(" state \"").append(state).append('"');
            if (node.isCheckable()) told.append(node.isChecked() ? " checked" : " unchecked");
            if (node.isSelected()) told.append(" selected");
            if (!node.isEnabled()) told.append(" disabled");
            if (node.isClickable()) told.append(" taps");
            if (node.isEditable()) told.append(" editable");
            if (node.isFocused()) told.append(" focused");
            if (node.isScrollable()) told.append(" scrolls");
            told.append("  x ").append(dp(at.left)).append("..").append(dp(at.right)).append(", y ").append(dp(at.top)).append("..").append(dp(at.bottom)).append('\n');
            shown.add(node);
        }
        for (int at = 0; at < node.getChildCount(); at++) {
            AccessibilityNodeInfo child = node.getChild(at);
            if (child != null) {
                tell(child, depth + 1, told);
            }
        }
    }

    private void send(int action, long start, float x, float y) {
        MotionEvent event = MotionEvent.obtain(start, SystemClock.uptimeMillis(), action, x, y, 0);
        event.setSource(InputDevice.SOURCE_TOUCHSCREEN);
        ui.injectInputEvent(event, true);
        event.recycle();
    }

    private void press(float x, float y, long millis) {
        long start = SystemClock.uptimeMillis();
        send(MotionEvent.ACTION_DOWN, start, x, y);
        SystemClock.sleep(millis);
        send(MotionEvent.ACTION_UP, start, x, y);
    }

    private void swipe(float x, float y, float toX, float toY, int millis) {
        long start = SystemClock.uptimeMillis();
        int steps = Math.max(4, millis / 16);
        send(MotionEvent.ACTION_DOWN, start, x, y);
        for (int step = 1; step <= steps; step++) {
            SystemClock.sleep(16);
            float part = (float) step / steps;
            send(MotionEvent.ACTION_MOVE, start, x + (toX - x) * part, y + (toY - y) * part);
        }
        send(MotionEvent.ACTION_UP, start, toX, toY);
    }

    private void key(int code) {
        long start = SystemClock.uptimeMillis();
        for (int action : new int[] {KeyEvent.ACTION_DOWN, KeyEvent.ACTION_UP}) {
            ui.injectInputEvent(new KeyEvent(start, SystemClock.uptimeMillis(), action, code, 0, 0), true);
        }
    }

    private String type(String text) {
        KeyEvent[] events = KeyCharacterMap.load(KeyCharacterMap.VIRTUAL_KEYBOARD).getEvents(text.toCharArray());
        if (events == null) {
            return "FAILED: only letters of a keyboard, or use write";
        }
        for (KeyEvent event : events) {
            ui.injectInputEvent(KeyEvent.changeTimeRepeat(event, SystemClock.uptimeMillis(), 0), true);
            SystemClock.sleep(12);
        }
        return "ok";
    }

    private String shell(String command) {
        InputStream said = new ParcelFileDescriptor.AutoCloseInputStream(ui.executeShellCommand(command));
        try (Scanner reader = new Scanner(said, "UTF-8").useDelimiter("\\A")) {
            return reader.hasNext() ? reader.next() : "";
        }
    }

    private String encoded(Bitmap whole, int width) {
        Bitmap plain = whole.copy(Bitmap.Config.ARGB_8888, false);
        Bitmap small = Bitmap.createScaledBitmap(plain, width, plain.getHeight() * width / plain.getWidth(), true);
        ByteArrayOutputStream bytes = new ByteArrayOutputStream();
        small.compress(Bitmap.CompressFormat.PNG, 100, bytes);
        return Base64.encodeToString(bytes.toByteArray(), Base64.NO_WRAP);
    }

    private String picture(int width) {
        return encoded(ui.takeScreenshot(), width);
    }

    // A tap, and what is seen every so many milliseconds after it.
    private String moments(Rect at, int count, int every, int width) {
        List<Bitmap> taken = new ArrayList<>();
        StringBuilder told = new StringBuilder();
        press(at.exactCenterX(), at.exactCenterY(), 40);
        long start = SystemClock.uptimeMillis();
        for (int number = 0; number < count; number++) {
            long wait = start + (long) number * every - SystemClock.uptimeMillis();
            if (wait > 0) SystemClock.sleep(wait);
            told.append(SystemClock.uptimeMillis() - start).append(' ');
            taken.add(ui.takeScreenshot());
        }
        int height = taken.get(0).getHeight() * width / taken.get(0).getWidth();
        Bitmap strip = Bitmap.createBitmap((width + 6) * count, height, Bitmap.Config.ARGB_8888);
        android.graphics.Canvas canvas = new android.graphics.Canvas(strip);
        for (int number = 0; number < count; number++) {
            Bitmap plain = taken.get(number).copy(Bitmap.Config.ARGB_8888, false);
            canvas.drawBitmap(Bitmap.createScaledBitmap(plain, width, height, true), (width + 6) * number, 0, null);
        }
        return told.append('\n').append(encoded(strip, strip.getWidth())).toString();
    }
}
