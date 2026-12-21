package dev.aratu.bench.views;

import android.app.Activity;
import android.content.Context;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.transition.ChangeBounds;
import android.transition.Fade;
import android.transition.TransitionManager;
import android.transition.TransitionSet;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.TextView;

import java.util.ArrayList;
import java.util.Collections;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/**
 * Native arm of {@code examples/cards}: a grid of {@code TextView}s that {@code TransitionManager}
 * takes from one layout to the next, dealt in the same order.
 */
public final class CardsActivity extends Activity {
    private static final int COUNT = 60;
    private static final int HAND = 4;
    private static final long PACE = 800;
    private static final int[] FACES = {
        0xffdc2626, 0xffd97706, 0xff059669, 0xff0891b2, 0xff7c3aed, 0xffdb2777
    };

    private final List<Integer> cards = new ArrayList<>();
    private final Map<Integer, View> views = new HashMap<>();
    private final Handler handler = new Handler(Looper.getMainLooper());
    private Grid grid;
    private int next = COUNT + 1;
    private int chance = 7;
    private int turn;

    /** Puts its children in rows, in the order of the cards. */
    private final class Grid extends ViewGroup {
        Grid(Context context) {
            super(context);
        }

        @Override
        protected void onMeasure(int width, int height) {
            int card = MeasureSpec.makeMeasureSpec(pixels(66), MeasureSpec.EXACTLY);
            for (int at = 0; at < getChildCount(); at++) {
                getChildAt(at).measure(card, card);
            }
            setMeasuredDimension(MeasureSpec.getSize(width), MeasureSpec.getSize(height));
        }

        @Override
        protected void onLayout(boolean changed, int left, int top, int right, int bottom) {
            int side = pixels(16);
            int card = pixels(66);
            int step = card + pixels(10);
            int columns = (right - left - 2 * side + pixels(10)) / step;
            int head = getRootWindowInsets().getSystemWindowInsetTop() + side;
            for (int at = 0; at < cards.size(); at++) {
                int x = side + at % columns * step;
                int y = head + at / columns * step;
                views.get(cards.get(at)).layout(x, y, x + card, y + card);
            }
        }
    }

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        grid = new Grid(this);
        grid.setBackgroundColor(0xffffffff);
        for (int card = 1; card <= COUNT; card++) {
            cards.add(card);
            add(card);
        }
        setContentView(grid);
        handler.postDelayed(this::deal, PACE);
    }

    private int pixels(int points) {
        return Math.round(points * getResources().getDisplayMetrics().density);
    }

    private void add(int card) {
        TextView view = new TextView(this);
        view.setText(String.valueOf(card));
        view.setTextSize(22);
        view.setTypeface(Typeface.DEFAULT_BOLD);
        view.setTextColor(0xffffffff);
        view.setGravity(Gravity.CENTER);
        GradientDrawable face = new GradientDrawable();
        face.setColor(FACES[card % FACES.length]);
        face.setCornerRadius(pixels(14));
        view.setBackground(face);
        views.put(card, view);
        grid.addView(view);
    }

    private int below(int limit) {
        chance = chance * 1_103_515_245 + 12_345;
        return (chance >>> 16) % Math.max(limit, 1);
    }

    private void deal() {
        TransitionManager.beginDelayedTransition(grid, new TransitionSet()
                .addTransition(new ChangeBounds())
                .addTransition(new Fade())
                .setDuration(400));
        switch (turn++ % 4) {
            case 0:
                for (int at = cards.size() - 1; at > 0; at--) {
                    Collections.swap(cards, at, below(at + 1));
                }
                break;
            case 1:
                for (int at = 0; at < HAND; at++) {
                    grid.removeView(views.remove(cards.remove(below(cards.size()))));
                }
                break;
            case 2:
                for (int at = 0; at < HAND; at++) {
                    cards.add(below(cards.size() + 1), next);
                    add(next++);
                }
                break;
            default:
                Collections.sort(cards);
        }
        grid.requestLayout();
        handler.postDelayed(this::deal, PACE);
    }
}
