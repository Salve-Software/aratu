package dev.aratu.notifications;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;

/** Shows a notification when its alarm goes off, and sets the alarms again after a restart. */
public final class AlarmReceiver extends BroadcastReceiver {
    @Override
    public void onReceive(Context context, Intent intent) {
        if (intent.getData() == null) {
            Alarms.scheduleAll(context);
            return;
        }
        Reminder reminder = Alarms.take(context, intent.getData().getSchemeSpecificPart());
        if (reminder != null) {
            Notifications.show(context, reminder);
        }
    }
}
