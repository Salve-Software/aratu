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
 * Native arm of the inbox of {@code examples/mail}: a {@code ListView} that reuses its rows, thrown
 * at the points a second in the extra {@code fling}.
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
            handler.postDelayed(() -> throwList(handler, list, pixels(speed)), 500);
        }
    }

    /** Throws the list at pixels a second, and back four seconds later, over and over. */
    private static void throwList(Handler handler, ListView list, int speed) {
        list.fling(speed);
        handler.postDelayed(() -> throwList(handler, list, -speed), 4_000);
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
