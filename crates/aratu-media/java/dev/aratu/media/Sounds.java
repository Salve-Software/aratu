package dev.aratu.media;

import android.media.AudioAttributes;
import android.media.SoundPool;
import android.os.Handler;
import android.os.HandlerThread;
import android.os.Process;
import android.util.Log;

import java.util.HashMap;
import java.util.HashSet;
import java.util.Map;
import java.util.Set;

/**
 * Short sounds, decoded ahead by a {@link SoundPool}. They are as loud as those of the keys, and silent
 * if the phone rings silently. One that is played before it is ready is heard as soon as it is. All of
 * it is on a thread of its own, as loading takes longer than a frame, and that of an app ends with it.
 */
final class Sounds {
    private static final String TAG = "Aratu";
    private static final int MOST_AT_ONCE = 16;
    private static final int LOADED = 0;

    private static final Handler HANDLER = createHandler();
    private static final Map<Integer, Integer> SAMPLES = new HashMap<>();
    private static final Set<Integer> READY = new HashSet<>();
    private static final Map<Integer, Float> WAITING = new HashMap<>();
    private static SoundPool pool;

    private Sounds() {}

    private static Handler createHandler() {
        HandlerThread thread =
                new HandlerThread("aratu-sounds", Process.THREAD_PRIORITY_AUDIO);
        thread.start();
        return new Handler(thread.getLooper());
    }

    static void load(int number, String path) {
        HANDLER.post(() -> {
            if (pool == null) {
                pool = createPool();
            }
            SAMPLES.put(number, pool.load(path, 1));
        });
    }

    private static SoundPool createPool() {
        AudioAttributes attributes = new AudioAttributes.Builder()
                .setUsage(AudioAttributes.USAGE_ASSISTANCE_SONIFICATION)
                .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
                .build();
        SoundPool created = new SoundPool.Builder()
                .setMaxStreams(MOST_AT_ONCE)
                .setAudioAttributes(attributes)
                .build();
        created.setOnLoadCompleteListener((from, sample, status) -> onLoaded(sample, status));
        return created;
    }

    private static void onLoaded(int sample, int status) {
        if (status != LOADED) {
            Log.w(TAG, "the system cannot play a sound: " + status);
            return;
        }
        READY.add(sample);
        for (Map.Entry<Integer, Integer> loaded : SAMPLES.entrySet()) {
            if (loaded.getValue() == sample) {
                Float volume = WAITING.remove(loaded.getKey());
                if (volume != null) {
                    playNow(loaded.getKey(), volume);
                }
            }
        }
    }

    // Before the sounds that wait to be loaded.
    static void play(int number, float volume) {
        HANDLER.postAtFrontOfQueue(() -> playNow(number, volume));
    }

    private static void playNow(int number, float volume) {
        Integer sample = SAMPLES.get(number);
        if (sample != null && READY.contains(sample)) {
            pool.play(sample, volume, volume, 1, 0, 1);
        } else {
            WAITING.put(number, volume);
        }
    }

    static void unload(int number) {
        HANDLER.post(() -> {
            WAITING.remove(number);
            Integer sample = SAMPLES.remove(number);
            if (sample != null) {
                READY.remove(sample);
                pool.unload(sample);
            }
        });
    }
}
