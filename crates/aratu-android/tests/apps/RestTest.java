package dev.aratu.tests;

import android.accessibilityservice.AccessibilityService;
import android.graphics.Bitmap;
import android.graphics.Rect;
import android.os.SystemClock;
import android.view.accessibility.AccessibilityNodeInfo;

/**
 * Leaves the `mail` example alone for a while, and looks at it and uses it then. An app that rests is
 * drawn in another way, which not every window takes.
 */
public final class RestTest extends AppTest {
    private static final long REST_MILLIS = 4_000;
    private static final long GLIDE_MILLIS = 2_000;
    private static final int DRAGGED = 240;
    private static final int BUTTONS_OF_SYSTEM = 64;
    private static final int STEP = 5;
    private static final int ALIKE = 10;
    private static final int MOST_OTHERS_PERCENT = 1;

    private final Rect changed = new Rect();

    public RestTest() {
        super("dev.aratu.mail");
    }

    @Override
    protected void runTests() {
        openApp();
        rest("once it is open");
        Rect list = boundsOf(list());
        drag(list.exactCenterX(), list.exactCenterY(), 0, -toPixels(DRAGGED), true);
        rest("once it was scrolled");
        ui.performGlobalAction(AccessibilityService.GLOBAL_ACTION_HOME);
        SystemClock.sleep(GLIDE_MILLIS);
        comeBackToApp();
        rest("once it is back");
        waitFor("a row", () -> findFirst(AccessibilityNodeInfo::isClickable))
                .performAction(AccessibilityNodeInfo.ACTION_CLICK);
        waitFor("what is in it", () -> list() == null ? findFirst(node -> true) : null);
        check("a touch opens a row after all of it", true);
    }

    private void rest(String when) {
        SystemClock.sleep(GLIDE_MILLIS);
        Rect rows = boundsOf(waitFor("the list", this::list));
        rows.bottom -= toPixels(BUTTONS_OF_SYSTEM);
        Bitmap before = takePicture();
        check("rows are drawn " + when, countOthers(before, null, rows) > 0);
        SystemClock.sleep(REST_MILLIS);
        int others = countOthers(before, takePicture(), rows);
        check("a rest changes nothing: " + others + " in " + changed.toShortString(),
                others * STEP * STEP * 100 < rows.width() * rows.height() * MOST_OTHERS_PERCENT);
    }

    private AccessibilityNodeInfo list() {
        return findFirst(node -> node.getCollectionInfo() != null);
    }

    // The edge of a letter is a little darker or lighter in the other way to draw.
    private int countOthers(Bitmap one, Bitmap other, Rect place) {
        int first = brightness(one.getPixel(place.left, place.top));
        int others = 0;
        changed.setEmpty();
        for (int y = place.top; y < place.bottom; y += STEP) {
            for (int x = place.left; x < place.right; x += STEP) {
                int expected = other == null ? first : brightness(other.getPixel(x, y));
                if (Math.abs(brightness(one.getPixel(x, y)) - expected) > ALIKE) {
                    others++;
                    changed.union(x, y);
                }
            }
        }
        return others;
    }
}
