package dev.aratu.tests;

import android.graphics.Bitmap;
import android.graphics.Color;
import android.graphics.Rect;
import android.view.accessibility.AccessibilityNodeInfo;

/** Reads the bill of the `services` example, whose pages the system draws. */
public final class PdfTest extends ServicesTest {
    private static final int TEAL = Color.rgb(15, 117, 110);
    private static final int NEARLY = 12;
    private static final float NEARER = 2.5f;

    @Override
    protected void runTests() {
        openApp();
        open("Read the bill");
        Rect page = boundsOf(waitFor("the first page", () -> pageOf(1)));
        await("its head is drawn, up to the side", () -> isLike(TEAL, colorAt(page, 0f, 0.03f)));
        check("and its paper is white", isLike(Color.WHITE, colorAt(page, 0.04f, 0.3f)));
        testZoom(page);
        open("1 of 3");
        await("the second page is where the first one was", () ->
                says("2 of 3") && pageOf(2) != null && boundsOf(pageOf(2)).top == page.top);
        await("and has a head too", () -> isLike(TEAL, colorAt(page, 0.5f, 0.03f)));
        open("2 of 3");
        await("the last one lies on its side", () -> {
            AccessibilityNodeInfo last = pageOf(3);
            return last != null && boundsOf(last).width() > boundsOf(last).height();
        });
    }

    private void testZoom(Rect page) {
        Rect title = part(page, 0.08f, 0.03f, 0.19f, 0.07f);
        int before = widthOfLetters(title);
        tap(title);
        tap(title);
        await("two taps bring the title nearer, and it is drawn again", () -> {
            Rect near = new Rect(page.left, title.top, page.right, title.bottom);
            float nearer = widthOfLetters(near) / (float) before;
            return Math.abs(nearer - NEARER) < 0.2f && sharpestStep(near) > 160;
        });
        tap(title);
        tap(title);
        await("two more bring it back", () -> widthOfLetters(title) == before);
    }

    private AccessibilityNodeInfo pageOf(int number) {
        return findFirst(node -> textOf(node).startsWith("Page " + number + " of 3"));
    }

    private static Rect part(Rect page, float left, float top, float right, float bottom) {
        return new Rect(page.left + (int) (left * page.width()),
                page.top + (int) (top * page.width() * 842 / 595),
                page.left + (int) (right * page.width()),
                page.top + (int) (bottom * page.width() * 842 / 595));
    }

    private int colorAt(Rect page, float across, float down) {
        Rect place = part(page, across, down, across, down);
        return takePicture().getPixel(place.left, place.top);
    }

    private static boolean isLike(int one, int other) {
        return Math.abs(Color.red(one) - Color.red(other)) < NEARLY
                && Math.abs(Color.green(one) - Color.green(other)) < NEARLY
                && Math.abs(Color.blue(one) - Color.blue(other)) < NEARLY;
    }

    // From the first to the last column with some white of the letters on the head.
    private int widthOfLetters(Rect area) {
        Bitmap screen = takePicture();
        int first = area.right;
        int last = area.left;
        for (int x = area.left; x < area.right; x++) {
            for (int y = area.top; y < area.bottom; y++) {
                if (Color.red(screen.getPixel(x, y)) > 128) {
                    first = Math.min(first, x);
                    last = Math.max(last, x);
                }
            }
        }
        return last - first;
    }

    private int sharpestStep(Rect area) {
        Bitmap screen = takePicture();
        int sharpest = 0;
        for (int y = area.top; y < area.bottom; y += 2) {
            for (int x = area.left + 1; x < area.right; x++) {
                int step = Color.red(screen.getPixel(x, y)) - Color.red(screen.getPixel(x - 1, y));
                sharpest = Math.max(sharpest, Math.abs(step));
            }
        }
        return sharpest;
    }
}
