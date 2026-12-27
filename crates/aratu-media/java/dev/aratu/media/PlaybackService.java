package dev.aratu.media;

import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.os.IBinder;
import android.util.Log;

/**
 * Keeps an app that plays alive while nobody sees it. It stays in the foreground, as the system calls
 * that, for some minutes after a pause, so that the user can go on from the lock screen.
 */
public final class PlaybackService extends Service {
    private static final String TAG = "Aratu";
    private static final String BUTTON = "dev.aratu.media.BUTTON";
    private static final long LONGEST_PAUSE_MILLIS = 10 * 60 * 1000;
    private static final Runnable STEP_BACK = PlaybackService::stepBack;

    private static volatile PlaybackService running;

    static void follow(Context context, boolean isActive) {
        PlaybackService service = running;
        SystemPlayer.HANDLER.removeCallbacks(STEP_BACK);
        if (service == null && isActive) {
            start(context);
        } else if (isActive) {
            service.comeToFront();
        } else if (service != null) {
            NotificationManager manager = service.getSystemService(NotificationManager.class);
            manager.notify(Controls.NOTIFICATION, Controls.notification(service));
            SystemPlayer.HANDLER.postDelayed(STEP_BACK, LONGEST_PAUSE_MILLIS);
        }
    }

    private static void start(Context context) {
        try {
            context.startForegroundService(new Intent(context, PlaybackService.class));
        } catch (IllegalStateException notAllowed) {
            Log.w(TAG, "it plays only as long as the system lets the app run", notAllowed);
        }
    }

    // Android 15 lets an app out of sight be heard only with its service in the foreground.
    static void comeBack() {
        PlaybackService service = running;
        if (service != null) {
            service.comeToFront();
        }
    }

    private static void stepBack() {
        PlaybackService service = running;
        if (service != null) {
            service.stopForeground(STOP_FOREGROUND_DETACH);
        }
    }

    // One that was only started has to come to the front, or the system ends the app: it stops itself then.
    static void stop(Context context) {
        SystemPlayer.HANDLER.removeCallbacks(STEP_BACK);
        if (running != null) {
            context.stopService(new Intent(context, PlaybackService.class));
        }
    }

    static PendingIntent press(Context context, int button) {
        Intent press = new Intent(context, PlaybackService.class).putExtra(BUTTON, button);
        return PendingIntent.getService(context, button, press,
                PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
    }

    private void comeToFront() {
        try {
            startForeground(Controls.NOTIFICATION, Controls.notification(this),
                    ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK);
        } catch (IllegalStateException notAllowed) {
            Log.w(TAG, "it plays only as long as the system lets the app run", notAllowed);
        }
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int number) {
        if (intent != null && intent.hasExtra(BUTTON)) {
            Controls.pressed(intent.getIntExtra(BUTTON, Controls.PAUSE), 0);
        } else {
            comeToFront();
            running = this;
            SystemPlayer.HANDLER.post(() -> Controls.tellService(this));
        }
        if (running == null) {
            stopSelf(number);
        }
        return START_NOT_STICKY;
    }

    @Override
    public void onDestroy() {
        running = null;
        getSystemService(NotificationManager.class).cancel(Controls.NOTIFICATION);
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }
}
