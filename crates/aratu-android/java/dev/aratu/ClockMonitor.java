package dev.aratu;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;

/** Tells native code each time that the clock or the time zone of the phone is set. */
final class ClockMonitor extends BroadcastReceiver {
    private ClockMonitor() {}

    static void start(Context context) {
        IntentFilter isSet = new IntentFilter(Intent.ACTION_TIME_CHANGED);
        isSet.addAction(Intent.ACTION_TIMEZONE_CHANGED);
        context.getApplicationContext().registerReceiver(new ClockMonitor(), isSet);
    }

    @Override
    public void onReceive(Context context, Intent intent) {
        changed();
    }

    private static native void changed();
}
