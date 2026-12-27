package dev.aratu.media;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.drawable.Icon;
import android.media.MediaMetadata;
import android.media.session.MediaSession;
import android.media.session.PlaybackState;
import android.os.Bundle;

import java.util.ArrayList;
import java.util.List;
import java.util.stream.IntStream;

/**
 * What the lock screen, headphones and a car show of a player, and what their buttons say. The system
 * keeps an app out of sight alive for it only with a service, which the app has in its manifest.
 */
final class Controls {
    static final int NOTIFICATION = 0x61726174;

    static final int PLAY = 0;
    static final int PAUSE = 1;
    private static final int NEXT = 2;
    private static final int PREVIOUS = 3;
    private static final int FORWARD = 4;
    private static final int BACK = 5;
    private static final int SEEK_TO = 6;

    private static final int PAUSED = 0;
    private static final int PLAYING = 1;
    private static final int WAITING = 2;

    private static final String CHANNEL = "playback";
    private static final int SIDE_OF_ARTWORK = 512;
    private static final long ALWAYS_THERE = PlaybackState.ACTION_PLAY | PlaybackState.ACTION_PAUSE
            | PlaybackState.ACTION_PLAY_PAUSE;
    private static final String[] ICONS = {
        "aratu_play", "aratu_pause", "aratu_next", "aratu_previous", "aratu_forward", "aratu_back"
    };

    private static MediaSession session;
    private static Shown shown;
    private static Bitmap artwork;

    private Controls() {}

    static native void pressed(int button, long millis);

    static boolean areDeclared(Context context) {
        try {
            ComponentName service = new ComponentName(context, PlaybackService.class);
            context.getPackageManager().getServiceInfo(service, 0);
            return true;
        } catch (PackageManager.NameNotFoundException isNotThere) {
            return false;
        }
    }

    static void setArtwork(byte[] file) {
        SystemPlayer.HANDLER.post(() -> {
            Bitmap read = file == null ? null : read(file);
            synchronized (Controls.class) {
                artwork = read;
            }
        });
    }

    private static Bitmap read(byte[] file) {
        BitmapFactory.Options options = new BitmapFactory.Options();
        options.inJustDecodeBounds = true;
        BitmapFactory.decodeByteArray(file, 0, file.length, options);
        int shorter = Math.min(options.outWidth, options.outHeight);
        options.inJustDecodeBounds = false;
        options.inSampleSize = Math.max(1, Integer.highestOneBit(Math.max(1, shorter / SIDE_OF_ARTWORK)));
        return BitmapFactory.decodeByteArray(file, 0, file.length, options);
    }

    static void show(Context activity, String[] words, String[] labels, int doing, int buttons,
            long position, long duration, float speed) {
        Context context = activity.getApplicationContext();
        Shown next = new Shown(words, labels, doing, buttons, position, duration, speed);
        SystemPlayer.HANDLER.post(() -> {
            tellSession(context, next);
            tellService(context);
        });
    }

    static void hide(Context activity) {
        Context context = activity.getApplicationContext();
        SystemPlayer.HANDLER.post(() -> {
            endSession();
            tellService(context);
        });
    }

    private static synchronized void tellSession(Context context, Shown next) {
        shown = next;
        if (session == null) {
            session = new MediaSession(context, "aratu");
            session.setCallback(new Buttons(), SystemPlayer.HANDLER);
            session.setSessionActivity(openApp(context));
        }
        session.setMetadata(next.metadata(artwork));
        session.setPlaybackState(next.state(context));
        session.setActive(true);
    }

    private static synchronized void endSession() {
        shown = null;
        if (session != null) {
            session.release();
            session = null;
        }
    }

    private static synchronized Shown shown() {
        return shown;
    }

    static void tellService(Context context) {
        Shown now = shown();
        if (now == null) {
            PlaybackService.stop(context);
        } else if (areDeclared(context)) {
            PlaybackService.follow(context, now.doing != PAUSED);
        }
    }

    // Its buttons are all that Android 11 and 12 have on the lock screen.
    static synchronized Notification notification(Context context) {
        NotificationManager manager = context.getSystemService(NotificationManager.class);
        CharSequence appName = context.getApplicationInfo().loadLabel(context.getPackageManager());
        manager.createNotificationChannel(
                new NotificationChannel(CHANNEL, appName, NotificationManager.IMPORTANCE_LOW));
        Notification.Builder notification = new Notification.Builder(context, CHANNEL)
                .setSmallIcon(icon(context, "aratu_playing"))
                .setContentIntent(openApp(context))
                .setVisibility(Notification.VISIBILITY_PUBLIC)
                .setCategory(Notification.CATEGORY_TRANSPORT)
                .setShowWhen(false);
        if (shown == null) {
            return notification.build();
        }
        List<Integer> buttons = shown.buttonsInARow();
        for (int button : buttons) {
            Icon icon = icon(context, ICONS[button]);
            PendingIntent press = PlaybackService.press(context, button);
            notification.addAction(
                    new Notification.Action.Builder(icon, shown.labels[button], press).build());
        }
        int[] whenSmall = IntStream.range(0, buttons.size()).toArray();
        return notification
                .setLargeIcon(artwork)
                .setContentTitle(shown.title)
                .setContentText(shown.artist)
                .setStyle(new Notification.MediaStyle()
                        .setMediaSession(session.getSessionToken())
                        .setShowActionsInCompactView(whenSmall))
                .build();
    }

    private static int iconNumber(Context context, String name) {
        return context.getResources().getIdentifier(name, "drawable", context.getPackageName());
    }

    private static Icon icon(Context context, String name) {
        return Icon.createWithResource(context, iconNumber(context, name));
    }

    private static PendingIntent openApp(Context context) {
        Intent intent = context.getPackageManager().getLaunchIntentForPackage(context.getPackageName());
        return intent == null ? null : PendingIntent.getActivity(context, NOTIFICATION, intent,
                PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
    }

    private static final class Shown {
        final String title;
        final String artist;
        final String album;
        final String[] labels;
        final int doing;
        final int buttons;
        final long position;
        final long duration;
        final float speed;

        Shown(String[] words, String[] labels, int doing, int buttons, long position, long duration,
                float speed) {
            title = words[0];
            artist = words[1];
            album = words[2];
            this.labels = labels;
            this.doing = doing;
            this.buttons = buttons;
            this.position = position;
            this.duration = duration;
            this.speed = speed;
        }

        private boolean has(int button) {
            return (buttons >> button & 1) != 0;
        }

        List<Integer> buttonsInARow() {
            boolean plays = doing == PLAYING || doing == WAITING;
            int[] all = {BACK, PREVIOUS, plays ? PAUSE : PLAY, NEXT, FORWARD};
            List<Integer> there = new ArrayList<>();
            for (int button : all) {
                if (has(button)) {
                    there.add(button);
                }
            }
            return there;
        }

        MediaMetadata metadata(Bitmap artwork) {
            MediaMetadata.Builder metadata = new MediaMetadata.Builder()
                    .putString(MediaMetadata.METADATA_KEY_TITLE, title)
                    .putString(MediaMetadata.METADATA_KEY_ARTIST, artist)
                    .putString(MediaMetadata.METADATA_KEY_ALBUM, album)
                    .putLong(MediaMetadata.METADATA_KEY_DURATION, duration);
            if (artwork != null) {
                metadata.putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, artwork);
            }
            return metadata.build();
        }

        PlaybackState state(Context context) {
            long actions = ALWAYS_THERE;
            actions |= has(NEXT) ? PlaybackState.ACTION_SKIP_TO_NEXT : 0;
            actions |= has(PREVIOUS) ? PlaybackState.ACTION_SKIP_TO_PREVIOUS : 0;
            actions |= has(SEEK_TO) ? PlaybackState.ACTION_SEEK_TO : 0;
            PlaybackState.Builder state = new PlaybackState.Builder();
            for (int button : new int[] {BACK, FORWARD}) {
                if (has(button)) {
                    String name = String.valueOf(button);
                    state.addCustomAction(name, labels[button], iconNumber(context, ICONS[button]));
                    actions |= PlaybackState.ACTION_REWIND | PlaybackState.ACTION_FAST_FORWARD;
                }
            }
            return state.setActions(actions).setState(systemState(), position, speed).build();
        }

        private int systemState() {
            switch (doing) {
                case PLAYING:
                    return PlaybackState.STATE_PLAYING;
                case WAITING:
                    return PlaybackState.STATE_BUFFERING;
                default:
                    return PlaybackState.STATE_PAUSED;
            }
        }
    }

    private static final class Buttons extends MediaSession.Callback {
        @Override
        public void onPlay() {
            pressed(PLAY, 0);
        }

        @Override
        public void onPause() {
            pressed(PAUSE, 0);
        }

        @Override
        public void onStop() {
            pressed(PAUSE, 0);
        }

        @Override
        public void onSkipToNext() {
            pressed(NEXT, 0);
        }

        @Override
        public void onSkipToPrevious() {
            pressed(PREVIOUS, 0);
        }

        @Override
        public void onFastForward() {
            pressed(FORWARD, 0);
        }

        @Override
        public void onRewind() {
            pressed(BACK, 0);
        }

        @Override
        public void onCustomAction(String name, Bundle extras) {
            pressed(Integer.parseInt(name), 0);
        }

        @Override
        public void onSeekTo(long millis) {
            pressed(SEEK_TO, millis);
        }
    }
}
