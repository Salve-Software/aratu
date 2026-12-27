package dev.aratu.notifications;

import android.app.AlarmManager;
import android.app.PendingIntent;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.net.Uri;
import android.os.Build;

import org.json.JSONException;

import java.time.ZoneId;

/** The alarms of the notifications for later. The system forgets them when the device restarts. */
final class Alarms {
    private static final String FILE = "aratu.notifications";

    private Alarms() {}

    static void schedule(Context context, Reminder reminder) {
        filesOf(context).edit().putString(reminder.id, reminder.toJson()).apply();
        long next = reminder.schedule.nextAfter(System.currentTimeMillis(), ZoneId.systemDefault());
        AlarmManager manager = context.getSystemService(AlarmManager.class);
        PendingIntent alarm = intentOf(context, reminder.id);
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S || manager.canScheduleExactAlarms()) {
            manager.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, next, alarm);
        } else {
            manager.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, next, alarm);
        }
    }

    static void cancel(Context context, String id) {
        filesOf(context).edit().remove(id).apply();
        context.getSystemService(AlarmManager.class).cancel(intentOf(context, id));
    }

    static void scheduleAll(Context context) {
        for (String id : filesOf(context).getAll().keySet()) {
            Reminder reminder = find(context, id);
            if (reminder != null) {
                schedule(context, reminder);
            }
        }
    }

    static Reminder takeDue(Context context, String id) {
        Reminder reminder = find(context, id);
        if (reminder != null && reminder.schedule.repeats()) {
            schedule(context, reminder);
        } else {
            filesOf(context).edit().remove(id).apply();
        }
        return reminder;
    }

    private static Reminder find(Context context, String id) {
        String json = filesOf(context).getString(id, null);
        try {
            return json == null ? null : Reminder.fromJson(id, json);
        } catch (JSONException invalid) {
            return null;
        }
    }

    private static PendingIntent intentOf(Context context, String id) {
        Intent intent = new Intent(context, AlarmReceiver.class)
                .setData(Uri.fromParts("notification", id, null));
        return PendingIntent.getBroadcast(context, 0, intent, PendingIntent.FLAG_IMMUTABLE);
    }

    private static SharedPreferences filesOf(Context context) {
        return context.getSharedPreferences(FILE, Context.MODE_PRIVATE);
    }
}
