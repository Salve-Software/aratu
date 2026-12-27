package dev.aratu.tests;

import android.accessibilityservice.AccessibilityService;
import android.graphics.Bitmap;
import android.graphics.Color;
import android.graphics.Rect;
import android.media.AudioAttributes;
import android.media.AudioFocusRequest;
import android.media.AudioManager;
import android.os.SystemClock;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityWindowInfo;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.function.BooleanSupplier;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/** The sea and the film of the `services` example, in sight and out of it. */
public final class MediaTest extends ServicesTest {
    private static final String BELL = "Ring a bell";
    private static final String SEA = "Play the sea";
    private static final Pattern TASK = Pattern.compile("taskId=(\\d+): dev\\.aratu\\.services/");
    private static final Pattern MIXED_BELL = Pattern.compile(String.format(" yes .* %x +%x ",
            AudioAttributes.USAGE_ASSISTANCE_SONIFICATION,
            AudioAttributes.CONTENT_TYPE_SONIFICATION));
    private static final long OUT_OF_SIGHT_MILLIS = 3_000;
    private static final long PAUSE_OF_FILM_MILLIS = 300;
    private static final int LENGTH_OF_DRAG = 300;
    private static final int HEARD_BY_NOBODY = 0;

    private AudioManager audio;

    @Override
    protected void runTests() {
        audio = getContext().getSystemService(AudioManager.class);
        int before = audio.getStreamVolume(AudioManager.STREAM_MUSIC);
        audio.setStreamVolume(AudioManager.STREAM_MUSIC, HEARD_BY_NOBODY, 0);
        try {
            openApp();
            testBell();
            testNewActivityInSameProcess();
            testInSight();
            testOutOfSight();
            testButtonsOutside();
            testAnotherApp();
            testFilm();
            testEnd();
        } finally {
            audio.setStreamVolume(AudioManager.STREAM_MUSIC, before, 0);
        }
    }

    private void testBell() {
        open(BELL);
        await("the bell rings", this::rings);
        await("and ends", () -> !rings());
    }

    // Android 17 tells nobody of what a `SoundPool` plays, but its mixer has it.
    private boolean rings() {
        return MIXED_BELL.matcher(shell("dumpsys media.audio_flinger")).find();
    }

    private void testNewActivityInSameProcess() {
        open(SEA);
        await("the sea is heard", audio::isMusicActive);
        check("the app has the right to be heard", hasFocus());
        openApp();
        await("it ends with its activity", () -> !audio.isMusicActive());
        await("which gives the right back", () -> !hasFocus());
        testBell();
    }

    // The history of the focus comes after those that have it.
    private boolean hasFocus() {
        String audio = shell("dumpsys audio");
        int stack = audio.indexOf("Audio Focus stack entries");
        return audio.substring(stack, audio.indexOf("focus policy", stack)).contains("pack: " + app);
    }

    private void testInSight() {
        open(SEA);
        await("the sea is heard", audio::isMusicActive);
        await("the row counts its seconds", () -> says("3 seconds of it"));
        check("the lock screen has its title", session().contains("The sea"));
        open(SEA);
        await("it stops", () -> !audio.isMusicActive());
        open(SEA);
        await("it goes on", audio::isMusicActive);
    }

    private void testOutOfSight() {
        ui.performGlobalAction(AccessibilityService.GLOBAL_ACTION_HOME);
        SystemClock.sleep(OUT_OF_SIGHT_MILLIS);
        check("it goes on out of sight", audio.isMusicActive());
        check("in a service in the foreground", service().contains("isForeground=true"));
        shell("cmd media_session dispatch pause");
        await("the button of headphones pauses it", () -> !audio.isMusicActive());
        shell("cmd media_session dispatch play");
        await("the button plays it again", audio::isMusicActive);
    }

    private void testButtonsOutside() {
        readAllWindows();
        ui.performGlobalAction(AccessibilityService.GLOBAL_ACTION_NOTIFICATIONS);
        for (String label : new String[] {"The sea", "Back 15 seconds", "Forward 15 seconds"}) {
            waitFor(label, () -> findOutside(label));
            check("the system shows: " + label, true);
        }
        pressOutside("Pause");
        await("its button pauses it", () -> !audio.isMusicActive());
        pressOutside("Play");
        await("its button plays it", audio::isMusicActive);
        ui.performGlobalAction(AccessibilityService.GLOBAL_ACTION_DISMISS_NOTIFICATION_SHADE);
    }

    private void pressOutside(String label) {
        AccessibilityNodeInfo button = waitFor(label, () -> findOutside(label));
        button.performAction(AccessibilityNodeInfo.ACTION_CLICK);
    }

    private AccessibilityNodeInfo findOutside(String label) {
        List<AccessibilityNodeInfo> found = new ArrayList<>();
        for (AccessibilityWindowInfo window : ui.getWindows()) {
            AccessibilityNodeInfo root = window.getRoot();
            if (root != null) {
                collect(root, node -> label.contentEquals(wordsOf(node)), found);
            }
        }
        return found.isEmpty() ? null : found.get(0);
    }

    private static CharSequence wordsOf(AccessibilityNodeInfo node) {
        CharSequence description = node.getContentDescription();
        return description != null ? description : textOf(node);
    }

    private void testAnotherApp() {
        AudioFocusRequest briefly =
                new AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN_TRANSIENT)
                        .setAudioAttributes(new AudioAttributes.Builder()
                                .setUsage(AudioAttributes.USAGE_ASSISTANCE_NAVIGATION_GUIDANCE)
                                .build())
                        .build();
        int answer = audio.requestAudioFocus(briefly);
        check("another app may speak: " + answer, answer == AudioManager.AUDIOFOCUS_REQUEST_GRANTED);
        await("it is silent for a voice", () -> !audio.isMusicActive());
        audio.abandonAudioFocusRequest(briefly);
        await("it goes on by itself after it", audio::isMusicActive);
        comeBackToApp();
        open(SEA);
        await("the app stops it", () -> !audio.isMusicActive());
    }

    private void testFilm() {
        Rect sea = boundsOf(reveal(SEA));
        drag(sea.exactCenterX(), sea.top, 0, -toPixels(LENGTH_OF_DRAG), true);
        AccessibilityNodeInfo film = waitFor("the film", () -> findText("The tide"));
        await("the film moves", () -> {
            int[] before = pixelsOf(film);
            SystemClock.sleep(PAUSE_OF_FILM_MILLIS);
            return !Arrays.equals(before, pixelsOf(film));
        });
        check("in the colors of the sky", Arrays.stream(pixelsOf(film))
                .allMatch(pixel -> Color.blue(pixel) > Color.red(pixel)));
        check("while the music of another app may go on", !audio.isMusicActive());
    }

    private void testEnd() {
        open(SEA);
        await("the sea is heard again", audio::isMusicActive);
        ui.performGlobalAction(AccessibilityService.GLOBAL_ACTION_HOME);
        SystemClock.sleep(OUT_OF_SIGHT_MILLIS);
        Matcher task = TASK.matcher(shell("am stack list"));
        check("the app has a task", task.find());
        shell("am stack remove " + task.group(1));
        await("it ends with the app that is swiped away", () -> !audio.isMusicActive());
        await("and so does the service", () -> !service().contains("isForeground=true"));
    }

    private String service() {
        return shell("dumpsys activity services " + app);
    }

    private int[] pixelsOf(AccessibilityNodeInfo film) {
        film.refresh();
        Rect place = boundsOf(film);
        Bitmap screen = ui.takeScreenshot().copy(Bitmap.Config.ARGB_8888, false);
        int row = place.top + place.height() / 4;
        int[] pixels = new int[place.width()];
        screen.getPixels(pixels, 0, place.width(), place.left, row, place.width(), 1);
        return pixels;
    }

    private boolean says(String line) {
        AccessibilityNodeInfo row = findFirst(node ->
                node.getText() != null && textOf(node).contains(line));
        return row != null;
    }

    private String session() {
        return shell("dumpsys media_session");
    }

    private void await(String what, BooleanSupplier condition) {
        long deadline = SystemClock.uptimeMillis() + TIMEOUT_MILLIS;
        while (!condition.getAsBoolean() && SystemClock.uptimeMillis() < deadline) {
            SystemClock.sleep(100);
        }
        check(what, condition.getAsBoolean());
    }
}
