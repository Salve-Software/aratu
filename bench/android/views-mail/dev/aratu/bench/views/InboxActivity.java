package dev.aratu.bench.views;

import android.app.Activity;
import android.graphics.Typeface;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.util.TypedValue;
import android.view.View;
import android.view.ViewGroup;
import android.widget.BaseAdapter;
import android.widget.LinearLayout;
import android.widget.ListView;
import android.widget.TextView;

/**
 * The inbox of the {@code mail} example with a {@code ListView}. The extra {@code fling} scrolls it
 * at that speed.
 */
public final class InboxActivity extends Activity {
    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        LinearLayout page = new LinearLayout(this);
        page.setOrientation(LinearLayout.VERTICAL);
        page.setBackgroundColor(0xffffffff);

        LinearLayout bar = new LinearLayout(this);
        bar.setOrientation(LinearLayout.VERTICAL);
        bar.setBackgroundColor(0xfff8fafc);
        bar.addView(label("Inbox", 32, 0xff0f172a, true));
        bar.addView(label(Messages.COUNT + " unread", 14, 0xff64748b, false));
        bar.setOnApplyWindowInsetsListener((view, insets) -> {
            int side = pixels(16);
            view.setPadding(side, insets.getSystemWindowInsetTop() + side, side, pixels(12));
            return insets;
        });
        page.addView(bar);

        ListView list = new ListView(this);
        list.setDivider(null);
        list.setAdapter(new BaseAdapter() {
            @Override
            public int getCount() {
                return Messages.COUNT;
            }

            @Override
            public Object getItem(int position) {
                return position;
            }

            @Override
            public long getItemId(int position) {
                return position;
            }

            @Override
            public View getView(int position, View reused, ViewGroup parent) {
                Entry entry = reused == null ? new Entry(InboxActivity.this) : (Entry) reused;
                entry.show(position, true);
                return entry;
            }
        });
        page.addView(list, new LinearLayout.LayoutParams(-1, 0, 1));
        getWindow().setDecorFitsSystemWindows(false);
        getWindow().setStatusBarColor(0);
        getWindow().setNavigationBarColor(0);
        getWindow().getDecorView().setSystemUiVisibility(View.SYSTEM_UI_FLAG_LAYOUT_STABLE
            | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION | View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR
            | View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR);
        setContentView(page);

        float speed = getIntent().getFloatExtra("fling", 0);
        if (speed != 0) {
            Handler handler = new Handler(Looper.getMainLooper());
            handler.postDelayed(() -> flingRepeatedly(handler, list, pixels(speed)), 500);
        }
    }

    private static void flingRepeatedly(Handler handler, ListView list, int speed) {
        list.fling(speed);
        handler.postDelayed(() -> flingRepeatedly(handler, list, -speed), 4_000);
    }

    private int pixels(float points) {
        return Math.round(points * getResources().getDisplayMetrics().density);
    }

    private TextView label(String text, int size, int color, boolean bold) {
        TextView label = new TextView(this);
        label.setText(text);
        label.setTextSize(TypedValue.COMPLEX_UNIT_DIP, size);
        label.setTextColor(color);
        label.setTypeface(bold ? Typeface.DEFAULT_BOLD : Typeface.DEFAULT);
        return label;
    }
}
