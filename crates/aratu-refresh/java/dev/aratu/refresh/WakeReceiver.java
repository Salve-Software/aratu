package dev.aratu.refresh;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;

/** Hears from other parts of the app, which send the action {@code dev.aratu.WAKE} to it alone. */
public final class WakeReceiver extends BroadcastReceiver {
    @Override
    public void onReceive(Context context, Intent told) {
        RefreshJob.atOnce(context, told.getExtras());
    }
}
