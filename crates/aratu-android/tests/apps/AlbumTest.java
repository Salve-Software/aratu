package dev.aratu.tests;

import android.graphics.Rect;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityNodeInfo.CollectionInfo;
import android.view.accessibility.AccessibilityNodeInfo.CollectionItemInfo;

import java.util.List;

/**
 * Looks at the grid in the `samples` example as TalkBack does, by its rows and columns, scrolls it until
 * another month is at the top, and takes a photo that the others make room for.
 */
public final class AlbumTest extends AppTest {
    private static final int LEAST_WIDTH = 100;
    private static final int GAP = 3;

    public AlbumTest() {
        super("dev.aratu.samples");
    }

    @Override
    protected void runTests() {
        openApp();
        waitFor("the sample", () -> findText("Album"))
                .performAction(AccessibilityNodeInfo.ACTION_CLICK);
        waitFor("the photos", () -> photos().size() > 9 ? photos().get(0) : null);
        testCells();
        testNewPhoto();
        testMonthAtTheTop();
    }

    private void testCells() {
        AccessibilityNodeInfo list = findFirst(AccessibilityNodeInfo::isScrollable);
        int width = toPoints(boundsOf(list).width());
        CollectionInfo table = list.getCollectionInfo();
        checkEquals("as many columns as fit", String.valueOf((width + GAP) / (LEAST_WIDTH + GAP)),
                String.valueOf(table.getColumnCount()));
        checkEquals("the month", "0, 0", cellOf(months().get(0)));
        checkEquals("the first photo", "1, 0", cellOf(photos().get(0)));
        checkEquals("the next one", "1, 1", cellOf(photos().get(1)));
        checkEquals("the first of the next line", "2, 0",
                cellOf(photos().get(table.getColumnCount())));
        Rect first = boundsOf(photos().get(0));
        Rect second = boundsOf(photos().get(1));
        check("a photo is a square", Math.abs(first.width() - first.height()) <= 1);
        check("they are side by side",
                first.top == second.top && second.left - first.right == toPixels(GAP));
    }

    private void testNewPhoto() {
        Rect first = boundsOf(photos().get(0));
        CharSequence day = photos().get(0).getContentDescription();
        findText("Take a photo").performAction(AccessibilityNodeInfo.ACTION_CLICK);
        await("a new one is the first, and that one the next", () -> {
            List<AccessibilityNodeInfo> now = photos();
            return boundsOf(now.get(0)).equals(first)
                    && day.equals(now.get(1).getContentDescription());
        });
    }

    private void testMonthAtTheTop() {
        String month = textOf(months().get(0));
        int top = boundsOf(months().get(0)).top;
        Rect list = boundsOf(findFirst(AccessibilityNodeInfo::isScrollable));
        for (int swipe = 0; swipe < 3; swipe++) {
            drag(list.exactCenterX(), list.bottom - toPixels(120), 0, -toPixels(420), false);
            becomesIdle(SETTLING_MILLIS);
        }
        await("another month is at the top, or pushed out by the next one", () -> {
            AccessibilityNodeInfo now = months().get(0);
            return !textOf(now).equals(month) && boundsOf(now).top <= top + 1;
        });
    }

    private static String cellOf(AccessibilityNodeInfo node) {
        CollectionItemInfo cell = node.getCollectionItemInfo();
        return cell.getRowIndex() + ", " + cell.getColumnIndex();
    }

    private List<AccessibilityNodeInfo> photos() {
        return findAll(node -> "android.widget.ImageView".contentEquals(node.getClassName()));
    }

    private List<AccessibilityNodeInfo> months() {
        return findAll(node -> node.isHeading() && node.getCollectionItemInfo() != null);
    }
}
