package dev.aratu.widgets;

import android.app.PendingIntent;
import android.appwidget.AppWidgetManager;
import android.appwidget.AppWidgetProviderInfo;
import android.content.Context;
import android.content.Intent;
import android.content.res.ColorStateList;
import android.content.res.Configuration;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Path;
import android.graphics.drawable.Icon;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.util.Log;
import android.util.SizeF;
import android.util.TypedValue;
import android.widget.RemoteViews;

import java.util.HashMap;
import java.util.List;
import java.util.Map;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/** Has Rust draw one widget in each size and appearance in which the launcher may show it. */
final class WidgetPainter {
    private static final String TAG = "Aratu";
    private static final float CORNER = 16;
    private static final float[] CELL = {88, 100};
    private static final int DIP = TypedValue.COMPLEX_UNIT_DIP;

    private final Context context;
    private final String name;
    private final float density;
    private final Configuration configuration;
    private long changesAt = Long.MAX_VALUE;

    WidgetPainter(Context context, String name) {
        this.context = context;
        this.name = name;
        density = context.getResources().getDisplayMetrics().density;
        configuration = context.getResources().getConfiguration();
    }

    long changesAtMillis() {
        return changesAt;
    }

    void show(AppWidgetManager manager, int id) {
        try {
            RemoteViews views = viewsFor(manager.getAppWidgetOptions(id));
            if (views != null) {
                manager.updateAppWidget(id, views);
            }
        } catch (JSONException error) {
            Log.e(TAG, "the widget " + name, error);
        }
    }

    void showInTheList(AppWidgetManager manager, AppWidgetProviderInfo info) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.VANILLA_ICE_CREAM) {
            return;
        }
        try {
            RemoteViews view = viewOf(info.targetCellWidth * CELL[0], info.targetCellHeight * CELL[1]);
            manager.setWidgetPreview(info.provider, AppWidgetProviderInfo.WIDGET_CATEGORY_HOME_SCREEN, view);
        } catch (JSONException error) {
            Log.e(TAG, "the widget " + name, error);
        }
    }

    // One for each way to hold the phone. The launcher takes the one that fits.
    private RemoteViews viewsFor(Bundle options) throws JSONException {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            List<SizeF> sizes = options.getParcelableArrayList(AppWidgetManager.OPTION_APPWIDGET_SIZES);
            Map<SizeF, RemoteViews> all = new HashMap<>();
            for (SizeF size : sizes == null ? List.<SizeF>of() : sizes) {
                all.put(size, viewOf(size.getWidth(), size.getHeight()));
            }
            if (!all.isEmpty()) {
                return new RemoteViews(all);
            }
        }
        float narrow = options.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH);
        float wide = options.getInt(AppWidgetManager.OPTION_APPWIDGET_MAX_WIDTH);
        float low = options.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_HEIGHT);
        float high = options.getInt(AppWidgetManager.OPTION_APPWIDGET_MAX_HEIGHT);
        if (Math.min(narrow, low) <= 0) {
            return null;
        }
        return new RemoteViews(viewOf(wide, low), viewOf(narrow, high));
    }

    private RemoteViews viewOf(float width, float height) throws JSONException {
        RemoteViews view = new RemoteViews(context.getPackageName(), find("layout", "aratu_widget"));
        int picture = find("id", "aratu_picture");
        Bitmap shown = bitmapOf(width, height);
        JSONObject told;
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            Bitmap inTheDark = bitmapOf(width, height);
            JSONObject toldInTheDark = draw(width, height, true, inTheDark);
            told = draw(width, height, false, shown);
            view.setIcon(picture, "setImageIcon",
                    Icon.createWithBitmap(shown), Icon.createWithBitmap(inTheDark));
            view.setColorStateList(android.R.id.background, "setBackgroundTintList",
                    colorAround(told), colorAround(toldInTheDark));
            addLinks(view, told.getJSONArray("links"));
        } else {
            int night = configuration.uiMode & Configuration.UI_MODE_NIGHT_MASK;
            told = draw(width, height, night == Configuration.UI_MODE_NIGHT_YES, shown);
            view.setImageViewBitmap(picture, rounded(shown));
        }
        view.setContentDescription(picture, told.getString("label"));
        view.setOnClickPendingIntent(
                android.R.id.background, open(told.isNull("opens") ? null : told.getString("opens")));
        changesAt = Math.min(changesAt, told.optLong("changes_at", Long.MAX_VALUE));
        return view;
    }

    private void addLinks(RemoteViews view, JSONArray links) throws JSONException {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) {
            return;
        }
        int all = find("id", "aratu_links");
        int id = find("id", "aratu_link");
        view.removeAllViews(all);
        for (int at = 0; at < links.length(); at++) {
            JSONObject link = links.getJSONObject(at);
            JSONArray frame = link.getJSONArray("frame");
            RemoteViews part = new RemoteViews(context.getPackageName(), find("layout", "aratu_link"));
            part.setViewLayoutMargin(id, RemoteViews.MARGIN_LEFT, (float) frame.getDouble(0), DIP);
            part.setViewLayoutMargin(id, RemoteViews.MARGIN_TOP, (float) frame.getDouble(1), DIP);
            part.setViewLayoutWidth(id, (float) frame.getDouble(2), DIP);
            part.setViewLayoutHeight(id, (float) frame.getDouble(3), DIP);
            part.setContentDescription(id, link.getString("label"));
            part.setOnClickPendingIntent(id, open(link.getString("opens")));
            view.addView(all, part);
        }
    }

    // It is seen where a launcher told of another size than it has.
    private static ColorStateList colorAround(JSONObject told) throws JSONException {
        JSONArray color = told.getJSONArray("background");
        return ColorStateList.valueOf(
                Color.argb(color.getInt(3), color.getInt(0), color.getInt(1), color.getInt(2)));
    }

    private PendingIntent open(String link) {
        Intent open = context.getPackageManager().getLaunchIntentForPackage(context.getPackageName());
        if (open == null) {
            return null;
        }
        if (link != null) {
            open.setAction(Intent.ACTION_VIEW).setData(Uri.parse(link));
        }
        int flags = PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE;
        return PendingIntent.getActivity(context, 0, open, flags);
    }

    private JSONObject draw(float width, float height, boolean isDark, Bitmap into) throws JSONException {
        double[] look = {
            width, height, density, configuration.fontScale, isDark ? 1 : 0, System.currentTimeMillis()
        };
        String told = draw(context, name, look, into);
        if (told == null) {
            throw new JSONException("this version of the app does not have it");
        }
        return new JSONObject(told);
    }

    private Bitmap bitmapOf(float width, float height) {
        int across = Math.max(1, Math.round(width * density));
        int down = Math.max(1, Math.round(height * density));
        return Bitmap.createBitmap(across, down, Bitmap.Config.ARGB_8888);
    }

    private Bitmap rounded(Bitmap picture) {
        int width = picture.getWidth();
        int height = picture.getHeight();
        Bitmap rounded = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888);
        Path edge = new Path();
        edge.addRoundRect(
                0, 0, width, height, CORNER * density, CORNER * density, Path.Direction.CW);
        Canvas canvas = new Canvas(rounded);
        canvas.clipPath(edge);
        canvas.drawBitmap(picture, 0, 0, null);
        return rounded;
    }

    private int find(String kind, String resource) {
        return context.getResources().getIdentifier(resource, kind, context.getPackageName());
    }

    private static native String draw(Context app, String name, double[] look, Bitmap into);
}
