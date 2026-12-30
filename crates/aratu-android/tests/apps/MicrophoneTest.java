package dev.aratu.tests;

import android.accessibilityservice.AccessibilityService;
import android.media.AudioManager;
import android.os.SystemClock;

/** Records a note in the `services` example, while its sea plays. An emulator hears nothing, but it records that. */
public final class MicrophoneTest extends ServicesTest {
    private static final long OUT_OF_SIGHT_MILLIS = 2_000;
    private static final int HEARD_BY_NOBODY = 0;

    private AudioManager audio;

    @Override
    protected void runTests() {
        audio = getContext().getSystemService(AudioManager.class);
        int before = audio.getStreamVolume(AudioManager.STREAM_MUSIC);
        audio.setStreamVolume(AudioManager.STREAM_MUSIC, HEARD_BY_NOBODY, 0);
        try {
            openApp();
            testBesideTheSea();
            openApp();
            testOutOfSight();
            testHearing();
        } finally {
            audio.setStreamVolume(AudioManager.STREAM_MUSIC, before, 0);
        }
    }

    private void testBesideTheSea() {
        open("Play the sea");
        await("the sea is heard", audio::isMusicActive);
        open("Record a note");
        choose(waitFor("the question of the system", () -> overTheApp(
                node -> textOf(node).equals("While using the app"))));
        await("the microphone is open", this::isRecording);
        await("the sea stands still for it", () -> !audio.isMusicActive());
        await("the note has two seconds", () -> says("Pause the note, 0:02"));
        open("Pause the note");
        await("the microphone rests", () -> !isRecording());
        await("the sea goes on", audio::isMusicActive);
    }

    private void testOutOfSight() {
        await("the note that nobody kept has ended", () -> !isRecording());
        open("Record a note");
        await("the app asks once", () -> says("Pause the note, 0:02"));
        ui.performGlobalAction(AccessibilityService.GLOBAL_ACTION_HOME);
        await("nothing is recorded out of sight", () -> !isRecording());
        SystemClock.sleep(OUT_OF_SIGHT_MILLIS);
        comeBackToApp();
        open("Go on with the note");
        await("the note goes on where it was", () -> says("Pause the note, 0:03"));
    }

    private void testHearing() {
        open("Keep the note");
        await("the microphone is closed", () -> !isRecording());
        open("Hear the note");
        await("the note is heard", audio::isMusicActive);
        await("for as long as it is", () -> says("Hear the note, 0:03"));
        await("and ends", () -> !audio.isMusicActive());
    }

    private boolean isRecording() {
        return !audio.getActiveRecordingConfigurations().isEmpty();
    }
}
