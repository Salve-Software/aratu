package dev.aratu.notifications;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;

/**
 * Shows a notification when its alarm goes off. It sets the alarms again after a restart, and when the
 * clock of the user was changed.
 */
public final class AlarmReceiver extends BroadcastReceiver {
    @Override
    public void onReceive(Context context, Intent intent) {
        if (intent.getData() == null) {
            Alarms.scheduleAll(context);
            return;
        }
        Reminder reminder = Alarms.takeDue(context, intent.getData().getSchemeSpecificPart());
        if (reminder != null) {
            Notifications.show(context, reminder);
        }
    }
}
