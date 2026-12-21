package dev.aratu.bench.views;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Typeface;
import android.text.TextUtils;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.ViewGroup;
import android.widget.TextView;

/** A row of the inbox, laid out by hand: one level of views, and shapes drawn on its canvas. */
final class Entry extends ViewGroup {
    private static final int INK = 0xff0f172a;
    private static final int MUTED = 0xff64748b;

    private final float density = getResources().getDisplayMetrics().density;
    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final TextView initials = label(16, 0xffffffff, true);
    private final TextView sender = label(16, INK, true);
    private final TextView time = label(13, MUTED, false);
    private final TextView subject = label(14, INK, false);
    private final TextView preview = label(14, MUTED, false);
    private int face;
    private boolean unread;

    Entry(Context context) {
        super(context);
        setWillNotDraw(false);
        initials.setGravity(Gravity.CENTER);
    }

    private TextView label(int size, int color, boolean bold) {
        TextView label = new TextView(getContext());
        label.setTextSize(TypedValue.COMPLEX_UNIT_DIP, size);
        label.setTextColor(color);
        label.setTypeface(bold ? Typeface.DEFAULT_BOLD : Typeface.DEFAULT);
        label.setSingleLine(true);
        label.setEllipsize(TextUtils.TruncateAt.END);
        label.setIncludeFontPadding(false);
        addView(label);
        return label;
    }

    void show(int index, boolean unread) {
        this.unread = unread;
        face = Messages.face(index);
        initials.setText(Messages.initials(index));
        sender.setText(Messages.sender(index));
        time.setText(Messages.time(index));
        subject.setText(Messages.subject(index));
        preview.setText(Messages.preview(index));
        invalidate();
    }

    private int pixels(float points) {
        return Math.round(points * density);
    }

    @Override
    protected void onMeasure(int wide, int tall) {
        int width = MeasureSpec.getSize(wide);
        int inside = width - pixels(80);
        int any = MeasureSpec.makeMeasureSpec(0, MeasureSpec.UNSPECIFIED);
        time.measure(any, any);
        int name = inside - pixels(unread ? 20 : 6) - time.getMeasuredWidth();
        sender.measure(MeasureSpec.makeMeasureSpec(name, MeasureSpec.AT_MOST), any);
        subject.measure(MeasureSpec.makeMeasureSpec(inside, MeasureSpec.AT_MOST), any);
        preview.measure(MeasureSpec.makeMeasureSpec(inside, MeasureSpec.AT_MOST), any);
        int side = MeasureSpec.makeMeasureSpec(pixels(44), MeasureSpec.EXACTLY);
        initials.measure(side, side);
        setMeasuredDimension(width, pixels(88));
    }

    @Override
    protected void onLayout(boolean changed, int left, int top, int right, int bottom) {
        int text = pixels(68);
        place(initials, pixels(12), pixels(12));
        place(sender, text + (unread ? pixels(14) : 0), pixels(13));
        place(time, right - left - pixels(12) - time.getMeasuredWidth(), pixels(15));
        place(subject, text, pixels(36));
        place(preview, text, pixels(56));
    }

    private static void place(TextView label, int x, int y) {
        label.layout(x, y, x + label.getMeasuredWidth(), y + label.getMeasuredHeight());
    }

    @Override
    protected void onDraw(Canvas canvas) {
        paint.setColor(face);
        canvas.drawCircle(pixels(34), pixels(34), pixels(22), paint);
        if (unread) {
            paint.setColor(0xff2563eb);
            canvas.drawCircle(pixels(72), pixels(22), pixels(4), paint);
        }
        paint.setColor(0xffe2e8f0);
        canvas.drawRect(0, getHeight() - pixels(1), getWidth(), getHeight(), paint);
    }
}
