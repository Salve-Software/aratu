package dev.aratu.tests;

import android.graphics.Rect;
import android.os.SystemClock;
import android.view.MotionEvent;
import android.view.accessibility.AccessibilityNodeInfo;

/**
 * Holds a job of the board in the `samples` example and takes it to the next list, to the last one, which
 * the board scrolls to, and to the trash.
 */
public final class BoardTest extends AppTest {
    private static final long HOLD_MILLIS = 700;
    private static final long LANDING_MILLIS = 1_000;
    private static final int MOVES = 25;

    public BoardTest() {
        super("dev.aratu.samples");
    }

    @Override
    protected void runTests() {
        openApp();
        waitFor("the sample", () -> findText("Board"))
                .performAction(AccessibilityNodeInfo.ACTION_CLICK);
        waitFor("the board", () -> findText("Paint the hull"));
        SystemClock.sleep(LANDING_MILLIS);
        Rect hull = placeOf("Paint the hull");
        Rect winch = placeOf("Oil the winch");
        check("the winch is in the next list", winch.left > hull.right);

        holdAndDrag(hull, winch.left + toPixels(40), winch.centerY(), 0);
        await("the hull is in that list too", () -> placeOf("Paint the hull").left == winch.left);

        Rect sail = placeOf("Mend the sail");
        float edge = getContext().getResources().getDisplayMetrics().widthPixels - toPixels(12);
        holdAndDrag(sail, edge, sail.centerY() + toPixels(6), 1_500);
        Rect deck = placeOf("Tar the deck");
        check("the sail is over the deck, in the last list", isOver(placeOf("Mend the sail"), deck));

        Rect screen = boundsOf(ui.getRootInActiveWindow());
        holdAndDrag(deck, screen.centerX(), screen.bottom - toPixels(90), 200);
        await("the deck is thrown away", () -> findText("Tar the deck") == null);
        check("and the sail is not", findText("Mend the sail") != null);
    }

    private static boolean isOver(Rect one, Rect other) {
        return one.left == other.left && one.bottom <= other.top;
    }

    private Rect placeOf(String job) {
        return boundsOf(waitFor(job, () -> findText(job)));
    }

    private void holdAndDrag(Rect job, float toX, float toY, long restMillis) {
        long start = SystemClock.uptimeMillis();
        float x = job.exactCenterX();
        float y = job.exactCenterY();
        send(MotionEvent.ACTION_DOWN, start, x, y);
        SystemClock.sleep(HOLD_MILLIS);
        for (int step = 1; step <= MOVES; step++) {
            float part = (float) step / MOVES;
            send(MotionEvent.ACTION_MOVE, start, x + (toX - x) * part, y + (toY - y) * part);
            SystemClock.sleep(FRAME_MILLIS);
        }
        SystemClock.sleep(restMillis);
        send(MotionEvent.ACTION_UP, start, toX, toY);
        SystemClock.sleep(LANDING_MILLIS);
    }
}
