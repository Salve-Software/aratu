package dev.aratu.bench.views;

import android.app.Activity;
import android.graphics.Typeface;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.util.TypedValue;
import android.view.Choreographer;
import android.view.View;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

/**
 * Native arm of {@code examples/article}: a {@code TextView} with all of the text in a {@code
 * ScrollView}, or one for each title and paragraph with the extra {@code labels}, thrown at the
 * points a second in {@code fling}; with {@code edit}, an {@code EditText} written in on every
 * frame.
 */
public final class ArticleActivity extends Activity {
    private static final int COUNT = 200;
    private static final int SECTION = 8;
    private static final String WRITTEN = "At noon the mud is warm and nothing moves. ";
    private static final String[] SENTENCES = {
        "The aratu is a small red crab that lives among the roots of the mangrove.",
        "It climbs.",
        "When the tide comes in it goes up the trunks, and when the tide leaves it comes down to eat.",
        "Nobody who has tried to catch one by hand has much good to say about their own reflexes.",
        "The roots hold the mud in place, and the mud holds everything else.",
        "At low water the channel is narrow enough to cross on foot, if you know where the holes are.",
        "Leaves fall all year, and the crabs take most of them before the water does.",
        "What they do not eat they bury, which is how the ground here came to be what it is.",
        "A single tree can feed a few hundred of them.",
        "Seen from the boat, the bank seems to move by itself.",
        "The fishermen say the noise stops a moment before rain; I have not been able to confirm it.",
        "They go sideways, of course, but on a trunk sideways is as good a way up as any.",
        "By evening the light comes in under the canopy and every wet root turns the same color.",
        "Then the tide turns, and it all begins again.",
    };

    private int typed;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        LinearLayout page = new LinearLayout(this);
        page.setOrientation(LinearLayout.VERTICAL);
        page.setBackgroundColor(0xffffffff);
        page.setOnApplyWindowInsetsListener((view, insets) -> {
            int side = pixels(20);
            view.setPadding(side, insets.getSystemWindowInsetTop() + side, side,
                    insets.getSystemWindowInsetBottom() + side);
            return insets;
        });
        ScrollView scroll = new ScrollView(this);
        scroll.addView(page);
        boolean edits = getIntent().getBooleanExtra("edit", false);
        if (getIntent().getBooleanExtra("labels", false)) {
            fill(page);
        } else {
            StringBuilder whole = new StringBuilder(paragraph(0));
            for (int index = 1; index < COUNT; index++) {
                whole.append("\n\n").append(paragraph(index));
            }
            TextView text = body(edits ? new EditText(this) : new TextView(this), whole.toString());
            page.addView(text);
            if (edits) {
                text.setBackground(null);
                text.setPadding(0, 0, 0, 0);
                Choreographer.getInstance().postFrameCallback(time -> write(text));
            }
        }
        getWindow().setDecorFitsSystemWindows(false);
        getWindow().setStatusBarColor(0);
        getWindow().setNavigationBarColor(0);
        getWindow().getDecorView().setSystemUiVisibility(View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR
                | View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR);
        setContentView(scroll);

        float speed = getIntent().getFloatExtra("fling", 0);
        if (speed != 0) {
            Handler handler = new Handler(Looper.getMainLooper());
            handler.postDelayed(() -> throwPage(handler, scroll, pixels(speed)), 500);
        }
    }

    /** Writes a character before the first line, on every frame. */
    private void write(TextView text) {
        text.getEditableText().insert(typed, WRITTEN, typed % WRITTEN.length(),
                typed % WRITTEN.length() + 1);
        typed++;
        Choreographer.getInstance().postFrameCallback(time -> write(text));
    }

    /** Throws the page at pixels a second, and back four seconds later, over and over. */
    private static void throwPage(Handler handler, ScrollView page, int speed) {
        page.fling(speed);
        handler.postDelayed(() -> throwPage(handler, page, -speed), 4_000);
    }

    private void fill(LinearLayout page) {
        for (int index = 0; index < COUNT; index++) {
            if (index % SECTION == 0) {
                TextView title = new TextView(this);
                title.setText((index / SECTION + 1) + ". The tide");
                title.setTextSize(TypedValue.COMPLEX_UNIT_DIP, 24);
                title.setTextColor(0xff0f172a);
                title.setTypeface(Typeface.DEFAULT_BOLD);
                page.addView(title, below());
            }
            page.addView(body(new TextView(this), paragraph(index)), below());
        }
    }

    private LinearLayout.LayoutParams below() {
        LinearLayout.LayoutParams place = new LinearLayout.LayoutParams(-1, -2);
        place.bottomMargin = pixels(16);
        return place;
    }

    private TextView body(TextView view, String text) {
        view.setText(text);
        view.setTextSize(TypedValue.COMPLEX_UNIT_DIP, 17);
        view.setLineHeight(pixels(26));
        view.setTextColor(0xff1e293b);
        return view;
    }

    private static String paragraph(int index) {
        int count = 4 + index * 7 % 6;
        StringBuilder text = new StringBuilder();
        for (int at = 0; at < count; at++) {
            text.append(at == 0 ? "" : " ").append(SENTENCES[(index * 5 + at * 3) % SENTENCES.length]);
        }
        return text.toString();
    }

    private int pixels(float points) {
        return Math.round(points * getResources().getDisplayMetrics().density);
    }
}
