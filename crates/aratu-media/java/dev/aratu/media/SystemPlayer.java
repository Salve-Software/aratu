package dev.aratu.media;

import android.content.Context;
import android.media.AudioAttributes;
import android.media.MediaPlayer;
import android.media.PlaybackParams;
import android.net.Uri;
import android.os.Handler;
import android.os.HandlerThread;
import android.os.PowerManager;
import android.util.Log;
import android.view.Surface;

import java.io.File;
import java.io.IOException;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;

/**
 * Plays one thing after the other with a {@link MediaPlayer}. Those of all players are on a thread of
 * their own, as some of their calls wait for the network. A film waits for its surface, or its sound
 * would begin alone.
 */
final class SystemPlayer {
    private static final String TAG = "Aratu";
    private static final long LONGEST_WAIT_MILLIS = 400;
    static final Handler HANDLER = createHandler();
    static final AudioAttributes ATTRIBUTES = new AudioAttributes.Builder()
            .setUsage(AudioAttributes.USAGE_MEDIA)
            .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
            .build();

    private static final int READY = 0;
    private static final int FILM_SIZE = 1;
    private static final int FILM_SHOWN = 2;
    private static final int STARTED = 3;
    private static final int WAITING = 4;
    private static final int SOUGHT = 5;
    private static final int ENDED = 6;
    private static final int FAILED = 7;

    private final Context context;
    private final long number;
    private int load;
    private MediaPlayer player;
    private volatile MediaPlayer prepared;
    private float speed = 1;
    private float wantedSpeed = 1;
    private boolean hasStarted;
    private boolean isViewed;
    private final List<Surface> surfaces = new ArrayList<>();
    private final Runnable start = this::start;

    SystemPlayer(Context activity, long number) {
        context = activity.getApplicationContext();
        this.number = number;
    }

    private static Handler createHandler() {
        HandlerThread thread = new HandlerThread("aratu-media");
        thread.start();
        return new Handler(thread.getLooper());
    }

    static native void told(long player, int load, int event, long first, long second);

    private void tell(int event, long first, long second) {
        told(number, load, event, first, second);
    }

    void open(int load, String address, boolean isFile) {
        Uri uri = isFile ? Uri.fromFile(new File(address)) : Uri.parse(address);
        HANDLER.post(() -> {
            releasePlayer();
            this.load = load;
            speed = 1;
            player = new MediaPlayer();
            player.setAudioAttributes(ATTRIBUTES);
            if (Controls.areDeclared(context)) {
                player.setWakeMode(context, PowerManager.PARTIAL_WAKE_LOCK);
            }
            listenToPlayer();
            showInLastSurface();
            try {
                player.setDataSource(context, uri);
                player.prepareAsync();
            } catch (IOException | IllegalArgumentException | SecurityException error) {
                Log.w(TAG, "cannot open " + uri, error);
                tell(FAILED, 0, MediaPlayer.MEDIA_ERROR_IO);
            }
        });
    }

    private void listenToPlayer() {
        player.setOnPreparedListener(ready -> {
            prepared = ready;
            tell(READY, ready.getDuration(), sizeOf(ready.getVideoWidth(), ready.getVideoHeight()));
        });
        player.setOnVideoSizeChangedListener((ready, width, height) -> {
            if (width > 0 && height > 0) {
                tell(FILM_SIZE, 0, sizeOf(width, height));
            }
        });
        player.setOnSeekCompleteListener(ready -> tell(SOUGHT, 0, 0));
        player.setOnCompletionListener(ready -> tell(ENDED, 0, 0));
        player.setOnErrorListener((broken, what, extra) -> {
            prepared = null;
            tell(FAILED, what, extra);
            return true;
        });
        player.setOnInfoListener((ready, what, extra) -> {
            if (what == MediaPlayer.MEDIA_INFO_BUFFERING_START) {
                tell(WAITING, 0, 0);
            } else if (what == MediaPlayer.MEDIA_INFO_BUFFERING_END) {
                tell(STARTED, 0, 0);
            } else if (what == MediaPlayer.MEDIA_INFO_VIDEO_RENDERING_START) {
                tell(FILM_SHOWN, 0, 0);
            }
            return true;
        });
    }

    private static long sizeOf(int width, int height) {
        return (long) width << Integer.SIZE | height;
    }

    void play(float speed) {
        HANDLER.post(() -> {
            wantedSpeed = speed;
            HANDLER.removeCallbacks(start);
            if (prepared != null && awaitsSurface()) {
                HANDLER.postDelayed(start, LONGEST_WAIT_MILLIS);
            } else {
                start();
            }
        });
    }

    private boolean awaitsSurface() {
        return isViewed && surfaces.isEmpty() && prepared.getVideoWidth() > 0;
    }

    private void start() {
        if (prepared != null) {
            prepared.start();
            hasStarted = true;
            setSpeed(wantedSpeed);
            tell(STARTED, 0, 0);
        }
    }

    private void setSpeed(float speed) {
        if (this.speed == speed) {
            return;
        }
        this.speed = speed;
        try {
            prepared.setPlaybackParams(new PlaybackParams().allowDefaults().setSpeed(speed).setPitch(1));
        } catch (IllegalArgumentException | IllegalStateException refused) {
            Log.w(TAG, "cannot play at " + speed, refused);
        }
    }

    void pause() {
        HANDLER.post(() -> {
            HANDLER.removeCallbacks(start);
            if (prepared != null && prepared.isPlaying()) {
                prepared.pause();
            }
        });
    }

    void seek(long millis) {
        HANDLER.post(() -> {
            if (prepared == null) {
                tell(SOUGHT, 0, 0);
            } else {
                prepared.seekTo(millis, MediaPlayer.SEEK_CLOSEST);
            }
        });
    }

    void setViewed(boolean isViewed) {
        HANDLER.post(() -> this.isViewed = isViewed);
    }

    void addSurface(Surface surface) {
        HANDLER.post(() -> {
            surfaces.add(surface);
            showInLastSurface();
            if (HANDLER.hasCallbacks(start)) {
                HANDLER.removeCallbacks(start);
                start();
            }
        });
    }

    // The system takes a surface back as soon as this returns.
    void removeSurface(Surface surface) {
        CountDownLatch isGone = new CountDownLatch(1);
        HANDLER.post(() -> {
            surfaces.remove(surface);
            showInLastSurface();
            isGone.countDown();
        });
        try {
            if (!isGone.await(LONGEST_WAIT_MILLIS, TimeUnit.MILLISECONDS)) {
                Log.w(TAG, "a player still shows its film in a surface that is gone");
            }
        } catch (InterruptedException stopped) {
            Thread.currentThread().interrupt();
        }
    }

    // One that is paused shows its frame there once it is asked for its place.
    private void showInLastSurface() {
        if (player == null) {
            return;
        }
        boolean hasSurface = !surfaces.isEmpty();
        player.setSurface(hasSurface ? surfaces.get(surfaces.size() - 1) : null);
        if (hasSurface && prepared != null && hasStarted && !prepared.isPlaying()) {
            prepared.seekTo(prepared.getCurrentPosition(), MediaPlayer.SEEK_CLOSEST);
        }
    }

    void setVolume(float volume) {
        HANDLER.post(() -> {
            if (player != null) {
                player.setVolume(volume, volume);
            }
        });
    }

    void setLooping(boolean isLooping) {
        HANDLER.post(() -> {
            if (prepared != null) {
                prepared.setLooping(isLooping);
            }
        });
    }

    long position() {
        MediaPlayer ready = prepared;
        try {
            return ready == null ? -1 : ready.getCurrentPosition();
        } catch (IllegalStateException released) {
            return -1;
        }
    }

    void unload() {
        HANDLER.post(this::releasePlayer);
    }

    private void releasePlayer() {
        HANDLER.removeCallbacks(start);
        prepared = null;
        hasStarted = false;
        if (player != null) {
            player.release();
            player = null;
        }
    }
}
