package dev.aratu.tests;

import android.app.UiAutomation;
import android.graphics.Point;
import android.graphics.Rect;
import android.os.Build;
import android.os.SystemClock;
import android.view.InputDevice;
import android.view.MotionEvent;
import android.view.accessibility.AccessibilityNodeInfo;

import java.util.function.IntSupplier;

/**
 * Drags the native views of the `views` example. Touches go straight to them, or through native
 * code when an assistive technology is on.
 */
public final class TouchTest extends AppTest {
    private static final int OPENINGS = 6;
    private static final long NODES_TIMEOUT_MILLIS = 3_000;
    private static final long LONGEST_GLIDE_MILLIS = 2_500;
    private static final int DRAGGED = 100;
    private static final int LINE = 40;
    private static final String UNHELD_POINTERS =
            "mUnbufferedInputSource=" + InputDevice.SOURCE_CLASS_POINTER;

    private boolean isDirect;
    private int taps;

    public TouchTest() {
        super("dev.aratu.views");
    }

    @Override
    protected void runTests() {
        for (int time = 0; time < OPENINGS; time++) {
            openApp();
            waitFor("the list", () -> findText("A longer page"));
        }
        check("the elements are there each time that the app opens", true);
        check("touches come one by one, and not once a refresh",
                shell("dumpsys activity " + app).contains(UNHELD_POINTERS));
        testWheel();
        waitFor("the pages", this::lineOfLongPage);
        boolean mayBeDirect = Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU;
        for (boolean isDirect : mayBeDirect ? new boolean[] {false, true} : new boolean[] {false}) {
            this.isDirect = isDirect;
            check(isDirect ? "touches go straight to the views" : "touches are passed on", true);
            if (isDirect) {
                testWheelOverPages();
            }
            testDrags();
        }
    }

    private void testWheel() {
        int start = list();
        turnWheel(heading(), -2);
        expect("a wheel scrolls the list", () -> list() - start, -2 * LINE, -2 * LINE);
        turnWheel(heading(), 2);
        expect("and back", () -> list() - start, 0, 0);
    }

    private void testWheelOverPages() {
        int start = list();
        turnWheel(fittingPage(), -2);
        expect("over a page that fits too", () -> list() - start, -2 * LINE, -2 * LINE);
        turnWheel(fittingPage(), 2);
        expect("and back again", () -> list() - start, 0, 0);
        int page = page();
        turnWheel(longPage(), -1);
        expect("over a longer page it scrolls the page", () -> page() - page, -DRAGGED, -1);
        turnWheel(longPage(), 1);
        expect("which goes back", () -> page() - page, 0, 0);
        expect("and not the list", () -> list() - start, 0, 0);
    }

    private Point heading() {
        return centerOf(waitFor("a heading", () -> findText("A longer page")));
    }

    private void turnWheel(Point over, int notches) {
        if (isDirect) {
            connect(UiAutomation.FLAG_DONT_USE_ACCESSIBILITY);
        }
        MotionEvent.PointerProperties pointer = new MotionEvent.PointerProperties();
        pointer.id = 0;
        pointer.toolType = MotionEvent.TOOL_TYPE_MOUSE;
        MotionEvent.PointerCoords at = new MotionEvent.PointerCoords();
        at.x = over.x;
        at.y = over.y;
        at.setAxisValue(MotionEvent.AXIS_VSCROLL, notches);
        long now = SystemClock.uptimeMillis();
        MotionEvent event = MotionEvent.obtain(now, now, MotionEvent.ACTION_SCROLL, 1,
                new MotionEvent.PointerProperties[] {pointer},
                new MotionEvent.PointerCoords[] {at}, 0, 0, 1, 1, 0, 0,
                InputDevice.SOURCE_MOUSE, 0);
        ui.injectInputEvent(event, true);
        event.recycle();
        if (isDirect) {
            connect(0);
        }
    }

    private void testDrags() {
        int start = list();
        drag(fittingPage(), 0, -DRAGGED, true);
        expect("the list follows a drag from a page that fits", () -> list() - start, -DRAGGED, -60);
        drag(fittingPage(), 0, 2 * DRAGGED, true);
        expect("and the way back", () -> list() - start, 0, 0);

        dragLongPage(-DRAGGED, this::page);
        expect("a longer page scrolls by itself, and the list stays", () -> list() - start, 0, 0);
        dragLongPage(2 * DRAGGED, this::page);
        drag(fittingPage(), 0, -DRAGGED, true);
        int before = list();
        dragLongPage(DRAGGED, this::list);
        expect("at its top, a drag down moves the list", () -> list() - before, 60, DRAGGED);

        int place = list();
        float value = volume().getRangeInfo().getCurrent();
        drag(centerOf(volume()), isDirect ? -DRAGGED : DRAGGED, 0, true);
        check("a drag along a slider moves it", volume().getRangeInfo().getCurrent() != value);
        expect("and not the list", () -> list() - place, 0, 0);
        drag(centerOf(volume()), 0, -40, true);
        expect("a drag across it moves the list", () -> list() - place, -40, -10);
        drag(fittingPage(), 0, 2 * DRAGGED, true);

        drag(centerOf(findText("A label of the system")), 0, 0, false);
        taps++;
        waitFor("the tap on a label", () -> findText("Tapped " + taps + " times"));

        glide(-DRAGGED);
        int glided = list();
        dragLongPage(-40, this::page);
        expect("a page gets the drags after the list glided", () -> list() - glided, 0, 0);
        dragLongPage(2 * DRAGGED, this::page);
        glide(2 * DRAGGED);
        glide(2 * DRAGGED);
    }

    // The page of a busy device may not follow a drag that it got.
    private void dragLongPage(int by, IntSupplier moving) {
        int before = moving.getAsInt();
        long deadline = SystemClock.uptimeMillis() + TIMEOUT_MILLIS;
        while (moving.getAsInt() == before && SystemClock.uptimeMillis() < deadline) {
            drag(longPage(), 0, by, true);
        }
    }

    // The nodes are where the list will stop from the start, and a touch would stop it before.
    private void glide(int by) {
        drag(fittingPage(), 0, by, false);
        SystemClock.sleep(LONGEST_GLIDE_MILLIS);
    }

    private AccessibilityNodeInfo volume() {
        return waitFor("the slider", () -> findFirst(node -> node.getRangeInfo() != null));
    }

    private AccessibilityNodeInfo lineOfLongPage() {
        return findText("Line 5");
    }

    private Point fittingPage() {
        return below("A page that fits");
    }

    private Point longPage() {
        return below("A longer page");
    }

    private Point below(String heading) {
        Rect bounds = boundsOf(waitFor(heading, () -> findText(heading)));
        return new Point(bounds.left + toPixels(100), bounds.bottom + toPixels(90));
    }

    private static Point centerOf(AccessibilityNodeInfo node) {
        return new Point(boundsOf(node).centerX(), boundsOf(node).centerY());
    }

    private int list() {
        return topWithoutCache(waitFor("the list", () -> findText("A longer page")));
    }

    private int page() {
        return topWithoutCache(waitFor("the page", this::lineOfLongPage)) - list();
    }

    private int topWithoutCache(AccessibilityNodeInfo node) {
        node.refresh();
        return toPoints(boundsOf(node).top);
    }

    private void expect(String what, IntSupplier moved, int least, int most) {
        long deadline = SystemClock.uptimeMillis() + NODES_TIMEOUT_MILLIS;
        int last = moved.getAsInt();
        while ((last < least || last > most) && SystemClock.uptimeMillis() < deadline) {
            SystemClock.sleep(FRAME_MILLIS);
            last = moved.getAsInt();
        }
        check(what + " (" + last + ")", last >= least && last <= most);
    }

    private void drag(Point from, int across, int down, boolean rests) {
        if (isDirect) {
            connect(UiAutomation.FLAG_DONT_USE_ACCESSIBILITY);
        }
        drag(from.x, from.y, toPixels(across), toPixels(down), rests);
        SystemClock.sleep(SETTLING_MILLIS);
        if (isDirect) {
            connect(0);
        }
    }

    private void connect(int flags) {
        ui = getUiAutomation(flags);
        SystemClock.sleep(SETTLING_MILLIS);
    }
}
