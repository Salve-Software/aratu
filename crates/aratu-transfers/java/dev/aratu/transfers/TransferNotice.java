package dev.aratu.transfers;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.Context;
import android.content.Intent;

/** What the user sees of the transfers that they began, while these go on. */
final class TransferNotice {
    private static final String ICON = "aratu_transfer";
    private static final String CHANNEL = "transfers";
    private static final int WHOLE = 1000;

    private TransferNotice() {}

    static Notification of(Context context, int terms, String channelName, String title,
            int thousandths) {
        context.getSystemService(NotificationManager.class).createNotificationChannel(
                new NotificationChannel(CHANNEL, channelName, NotificationManager.IMPORTANCE_LOW));
        int icon = context.getResources()
                .getIdentifier(ICON, "drawable", context.getPackageName());
        return new Notification.Builder(context, CHANNEL)
                .setSmallIcon(icon)
                .setContentTitle(title)
                .setProgress(WHOLE, Math.max(thousandths, 0), thousandths < 0)
                .setCategory(Notification.CATEGORY_PROGRESS)
                .setOnlyAlertOnce(true)
                .setContentIntent(openApp(context, terms))
                .addAction(new Notification.Action.Builder(null,
                        context.getText(android.R.string.cancel), stop(context, terms)).build())
                .build();
    }

    private static PendingIntent openApp(Context context, int terms) {
        Intent intent = context.getPackageManager()
                .getLaunchIntentForPackage(context.getPackageName());
        return intent == null ? null
                : PendingIntent.getActivity(context, terms, intent, PendingIntent.FLAG_IMMUTABLE);
    }

    private static PendingIntent stop(Context context, int terms) {
        Intent intent = new Intent(context, TransferStop.class).putExtra(TransferStop.TERMS, terms);
        return PendingIntent.getBroadcast(context, terms, intent, PendingIntent.FLAG_IMMUTABLE);
    }
}
