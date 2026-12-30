package dev.aratu.microphone;

import android.content.Context;
import android.media.AudioAttributes;
import android.media.AudioFocusRequest;
import android.media.AudioManager;
import android.media.AudioRecordingConfiguration;
import android.media.MediaRecorder;
import android.os.Build;
import android.util.Log;

import java.io.File;
import java.io.IOException;
import java.util.ArrayList;
import java.util.List;

/**
 * Records one channel, AAC in an MPEG-4 file. It is of a thread of Rust. A pause ends a part of it, as a recorder that
 * stands still keeps the microphone, with the light that says so.
 */
final class SystemRecorder {
    private static final int SAMPLES_IN_SECOND = 44_100;
    private static final int BITS_IN_SECOND = 64_000;

    private final Context context;
    private final AudioManager sound;
    private final File file;
    private final List<File> parts = new ArrayList<>();
    private final AudioFocusRequest silence =
            new AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN_TRANSIENT_EXCLUSIVE)
                    .setAudioAttributes(new AudioAttributes.Builder()
                            .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH).build())
                    .build();
    private MediaRecorder recorder;

    SystemRecorder(Context context, String path) {
        this.context = context;
        sound = context.getSystemService(AudioManager.class);
        file = new File(path);
    }

    boolean goOn() {
        File part = new File(file.getPath() + "." + parts.size());
        recorder = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S ? new MediaRecorder(context)
                : new MediaRecorder();
        try {
            open(part);
            parts.add(part);
            return true;
        } catch (IOException | RuntimeException refused) {
            Log.w("Aratu", "cannot record", refused);
            close();
            part.delete();
            return false;
        }
    }

    private void open(File part) throws IOException {
        recorder.setAudioSource(MediaRecorder.AudioSource.MIC);
        recorder.setOutputFormat(MediaRecorder.OutputFormat.MPEG_4);
        recorder.setAudioEncoder(MediaRecorder.AudioEncoder.AAC);
        recorder.setAudioChannels(1);
        recorder.setAudioSamplingRate(SAMPLES_IN_SECOND);
        recorder.setAudioEncodingBitRate(BITS_IN_SECOND);
        recorder.setOutputFile(part);
        recorder.prepare();
        sound.requestAudioFocus(silence);
        recorder.start();
    }

    void pause() {
        if (recorder == null) {
            return;
        }
        try {
            recorder.stop();
        } catch (RuntimeException nothingWasHeard) {
            parts.remove(parts.size() - 1).delete();
        } finally {
            close();
        }
    }

    private void close() {
        recorder.release();
        recorder = null;
        sound.abandonAudioFocusRequest(silence);
    }

    // Android gives an app nothing but silence while something else has the microphone, such as a call.
    boolean isHeard() {
        AudioRecordingConfiguration now = recorder.getActiveRecordingConfiguration();
        return now == null || !now.isClientSilenced();
    }

    int amplitude() {
        return recorder.getMaxAmplitude();
    }

    boolean end() {
        pause();
        try {
            return !parts.isEmpty() && Parts.join(parts, file);
        } catch (IOException | RuntimeException refused) {
            Log.w("Aratu", "cannot keep a recording", refused);
            return false;
        } finally {
            parts.forEach(File::delete);
        }
    }
}
