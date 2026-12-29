package dev.aratu.media;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.media.AudioFocusRequest;
import android.media.AudioManager;

/**
 * The right to be heard, which Android calls the focus of sound: the app asks for it as one, and loses it
 * to a call or to another app that plays. Pulling the headphones out ends it too, or all in the room
 * would hear what was for one.
 */
final class Session {
    private static final int GRANTED = 0;
    private static final int INTERRUPTED = 1;
    private static final int MAY_GO_ON = 2;
    private static final int STOPPED = 3;

    private static final AudioFocusRequest REQUEST =
            new AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
                    .setAudioAttributes(SystemPlayer.ATTRIBUTES)
                    .setAcceptsDelayedFocusGain(true)
                    .setOnAudioFocusChangeListener(Session::onFocusChanged, SystemPlayer.HANDLER)
                    .build();
    private static BroadcastReceiver headphones;

    private Session() {}

    static native void told(int news);

    static void ask(Context activity) {
        Context context = activity.getApplicationContext();
        SystemPlayer.HANDLER.post(() -> {
            PlaybackService.comeBack();
            listenToHeadphones(context);
            int answer = managerOf(context).requestAudioFocus(REQUEST);
            if (answer == AudioManager.AUDIOFOCUS_REQUEST_GRANTED) {
                told(GRANTED);
            } else {
                boolean comesLater = answer == AudioManager.AUDIOFOCUS_REQUEST_DELAYED;
                told(comesLater ? INTERRUPTED : STOPPED);
            }
        });
    }

    static void leave(Context activity) {
        Context context = activity.getApplicationContext();
        SystemPlayer.HANDLER.post(() -> {
            managerOf(context).abandonAudioFocusRequest(REQUEST);
            if (headphones != null) {
                context.unregisterReceiver(headphones);
                headphones = null;
            }
        });
    }

    private static AudioManager managerOf(Context context) {
        return context.getSystemService(AudioManager.class);
    }

    // For a voice that tells the way the system makes the app quieter by itself.
    private static void onFocusChanged(int change) {
        if (change == AudioManager.AUDIOFOCUS_GAIN) {
            told(MAY_GO_ON);
        } else if (change == AudioManager.AUDIOFOCUS_LOSS) {
            told(STOPPED);
        } else if (change == AudioManager.AUDIOFOCUS_LOSS_TRANSIENT) {
            told(INTERRUPTED);
        }
    }

    private static void listenToHeadphones(Context context) {
        if (headphones != null) {
            return;
        }
        headphones = new BroadcastReceiver() {
            @Override
            public void onReceive(Context context, Intent intent) {
                told(STOPPED);
            }
        };
        IntentFilter areGone = new IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY);
        context.registerReceiver(headphones, areGone, null, SystemPlayer.HANDLER);
    }
}
