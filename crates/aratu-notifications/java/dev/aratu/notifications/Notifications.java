package dev.aratu.notifications;

import android.Manifest;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.Context;
import android.content.Intent;
import android.net.Uri;
import android.os.Build;

import dev.aratu.AratuActivity;

import java.util.function.Consumer;

/** Shows notifications, now or with an alarm. */
final class Notifications {
    private static final String CHANNEL = "default";
    private static final String ICON = "aratu_notification";

    private Notifications() {}

    static void requestPermission(AratuActivity activity, Consumer<Boolean> onAnswer) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) {
            onAnswer.accept(managerOf(activity).areNotificationsEnabled());
            return;
        }
        activity.requestPermissions(
                new String[] {Manifest.permission.POST_NOTIFICATIONS}, onAnswer);
    }

    static void show(Context context, String id, String title, String body, String link,
            long delayMillis) {
        Reminder reminder = new Reminder(id, title, body, link,
                System.currentTimeMillis() + delayMillis);
        cancel(context, id);
        if (delayMillis > 0) {
            Alarms.schedule(context, reminder);
        } else {
            show(context, reminder);
        }
    }

    static void show(Context context, Reminder reminder) {
        NotificationManager manager = managerOf(context);
        CharSequence appName = context.getApplicationInfo().loadLabel(context.getPackageManager());
        manager.createNotificationChannel(new NotificationChannel(
                CHANNEL, appName, NotificationManager.IMPORTANCE_HIGH));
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
        manager.notify(reminder.id, 0, notification);
    }

    static void cancel(Context context, String id) {
        Alarms.cancel(context, id);
        managerOf(context).cancel(id, 0);
    }

    private static PendingIntent openApp(Context context, Reminder reminder) {
        Intent intent = new Intent(context, AratuActivity.class);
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
