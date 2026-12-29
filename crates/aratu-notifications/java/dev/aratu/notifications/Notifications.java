package dev.aratu.notifications;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.Context;
import android.content.Intent;
import android.net.Uri;

/** Shows notifications, now or with an alarm. */
public final class Notifications {
    private static final String CHANNEL = "default";
    private static final String ICON = "aratu_notification";

    private Notifications() {}

    static void show(Context context, String id, String title, String body, String link,
            Schedule schedule) {
        Reminder reminder = new Reminder(id, title, body, link, schedule);
        cancel(context, id);
        if (schedule.followsClock() || schedule.millis > System.currentTimeMillis()) {
            Alarms.schedule(context, reminder);
        } else {
            show(context, reminder);
        }
    }

    /** Shows a notification now, also while the app has no screen. The link may be null. */
    public static void show(Context context, String id, String title, String body, String link) {
        show(context, new Reminder(id, title, body, link, Schedule.after(0)));
    }

    /** Makes the channel of the app, which the user finds in the settings by its name. */
    public static void createChannel(Context context) {
        CharSequence appName = context.getApplicationInfo().loadLabel(context.getPackageManager());
        managerOf(context).createNotificationChannel(new NotificationChannel(
                CHANNEL, appName, NotificationManager.IMPORTANCE_HIGH));
    }

    static void show(Context context, Reminder reminder) {
        createChannel(context);
        int icon = context.getResources()
                .getIdentifier(ICON, "drawable", context.getPackageName());
        Notification notification = new Notification.Builder(context, CHANNEL)
                .setSmallIcon(icon)
                .setContentTitle(reminder.title)
                .setContentText(reminder.body)
                .setStyle(new Notification.BigTextStyle().bigText(reminder.body))
                .setContentIntent(openApp(context, reminder))
                .setAutoCancel(true)
                .build();
        managerOf(context).notify(reminder.id, 0, notification);
    }

    static void dismissAll(Context context) {
        managerOf(context).cancelAll();
    }

    static void cancel(Context context, String id) {
        Alarms.cancel(context, id);
        managerOf(context).cancel(id, 0);
    }

    private static PendingIntent openApp(Context context, Reminder reminder) {
        Intent intent = context.getPackageManager()
                .getLaunchIntentForPackage(context.getPackageName());
        if (intent == null) {
            return null;
        }
        if (reminder.link != null) {
            intent.setAction(Intent.ACTION_VIEW).setData(Uri.parse(reminder.link));
        }
        return PendingIntent.getActivity(context, reminder.id.hashCode(), intent,
                PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
    }

    private static NotificationManager managerOf(Context context) {
        return context.getSystemService(NotificationManager.class);
    }
}
