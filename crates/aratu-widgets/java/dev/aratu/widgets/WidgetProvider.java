package dev.aratu.widgets;

import android.app.AlarmManager;
import android.app.PendingIntent;
import android.appwidget.AppWidgetManager;
import android.appwidget.AppWidgetProvider;
import android.appwidget.AppWidgetProviderInfo;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.os.Build;
import android.os.Bundle;
import android.os.Process;

import dev.aratu.AratuApplication;

import java.util.Set;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * Shows a widget as the picture that the Rust code of the app draws. Each has a class of its own, which the tool
 * writes: Android knows widgets by their classes.
 */
public abstract class WidgetProvider extends AppWidgetProvider {
    private static final String PREFIX = "Widget_";
    private static final Set<String> CLOCK_AND_LANGUAGE = Set.of(
            Intent.ACTION_LOCALE_CHANGED,
            Intent.ACTION_TIMEZONE_CHANGED,
            Intent.ACTION_TIME_CHANGED);
    private static final long MOST_LATE_MILLIS = 10 * 60_000;
    private static final ExecutorService PAINTER = Executors.newSingleThreadExecutor(
            work -> new Thread(work, "aratu-widgets"));
    private static boolean isRegistered;

    // Rust calls it when they have something new to show.
    static void drawAgain(Context context) {
        PAINTER.execute(() -> {
            Process.setThreadPriority(Process.THREAD_PRIORITY_BACKGROUND);
            AppWidgetManager manager = AppWidgetManager.getInstance(context);
            String app = context.getPackageName();
            for (AppWidgetProviderInfo info : manager.getInstalledProvidersForPackage(app, null)) {
                String name = nameOf(info.provider);
                if (name != null) {
                    draw(context, info.provider, manager.getAppWidgetIds(info.provider));
                    if (isMissingInTheList(info)) {
                        new WidgetPainter(context, name).showInTheList(manager, info);
                    }
                }
            }
        });
    }

    private static boolean isMissingInTheList(AppWidgetProviderInfo info) {
        return Build.VERSION.SDK_INT >= Build.VERSION_CODES.VANILLA_ICE_CREAM
                && info.generatedPreviewCategories == 0;
    }

    @Override
    public void onReceive(Context context, Intent intent) {
        super.onReceive(context, intent);
        if (CLOCK_AND_LANGUAGE.contains(intent.getAction())) {
            AppWidgetManager manager = AppWidgetManager.getInstance(context);
            onUpdate(context, manager, manager.getAppWidgetIds(new ComponentName(context, getClass())));
        }
    }

    @Override
    public void onUpdate(Context context, AppWidgetManager manager, int[] ids) {
        if (ids.length == 0) {
            return;
        }
        PendingResult result = goAsync();
        PAINTER.execute(() -> {
            Process.setThreadPriority(Process.THREAD_PRIORITY_DEFAULT);
            draw(context, new ComponentName(context, getClass()), ids);
            result.finish();
        });
    }

    @Override
    public void onAppWidgetOptionsChanged(
            Context context, AppWidgetManager manager, int id, Bundle options) {
        onUpdate(context, manager, new int[] {id});
    }

    private static String nameOf(ComponentName provider) {
        String name = provider.getClassName();
        int at = name.lastIndexOf('.') + 1;
        return name.startsWith(PREFIX, at) ? name.substring(at + PREFIX.length()) : null;
    }

    private static void draw(Context context, ComponentName provider, int[] ids) {
        AratuApplication.load(context);
        if (!isRegistered) {
            register();
            isRegistered = true;
        }
        AppWidgetManager manager = AppWidgetManager.getInstance(context);
        WidgetPainter painter = new WidgetPainter(context, nameOf(provider));
        for (int id : ids) {
            painter.show(manager, id);
        }
        if (painter.changesAtMillis() < Long.MAX_VALUE) {
            drawAt(context, provider, painter.changesAtMillis());
        }
    }

    // It does not wake the phone, which nobody looks at then.
    private static void drawAt(Context context, ComponentName provider, long time) {
        int[] all = AppWidgetManager.getInstance(context).getAppWidgetIds(provider);
        Intent update = new Intent(AppWidgetManager.ACTION_APPWIDGET_UPDATE)
                .setComponent(provider)
                .putExtra(AppWidgetManager.EXTRA_APPWIDGET_IDS, all);
        int flags = PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE;
        PendingIntent later = PendingIntent.getBroadcast(context, 0, update, flags);
        AlarmManager alarms = context.getSystemService(AlarmManager.class);
        alarms.setWindow(AlarmManager.RTC, time, MOST_LATE_MILLIS, later);
    }

    private static native void register();
}
