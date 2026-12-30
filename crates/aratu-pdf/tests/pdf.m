// Reads the bill of the `services` example from inside its process: what PDFKit draws of it, from near too, and what a
// screen reader gets of its words.
#import "../../aratu-metal/tests/rows_test.h"

static const int TEAL = (15 + 117 + 110) / 3;
static const int WHITE = 255;

static UIAccessibilityElement *pageOf(int number) {
    NSString *label = [NSString stringWithFormat:@"Page %d of 3", number];
    return elementLabeled(label);
}

static int brightnessOf(int page, CGFloat across, CGFloat down) {
    CGRect frame = [pageOf(page) accessibilityFrame];
    CGFloat width = frame.size.width;
    return brightnessAt(CGPointMake(frame.origin.x + across * width, frame.origin.y + down * width));
}

static BOOL isNearly(int one, int other) {
    return abs(one - other) < 8;
}

static void runTests(void) {
    waitUntil(@"the app is open", ^BOOL { return elementLabeled(@"Notify now") != nil; });
    tap(@"Read the bill, A PDF of three pages");
    waitUntil(@"the head of the first page is drawn, up to the side", ^BOOL {
        return pageOf(1) && isNearly(brightnessOf(1, 0.01, 0.04), TEAL);
    });
    check(@"and its paper is white", ^BOOL {
        return isNearly(brightnessOf(1, 0.04, 0.5), WHITE);
    });
    waitUntil(@"the counter goes to the next page", ^BOOL {
        return [elementLabeled(@"1 of 3") accessibilityActivate];
    });
    waitUntil(@"which has a head too", ^BOOL {
        return elementLabeled(@"2 of 3") && isNearly(brightnessOf(2, 0.5, 0.04), TEAL);
    });
    check(@"the counter goes on", ^BOOL {
        return [elementLabeled(@"2 of 3") accessibilityActivate];
    });
    waitUntil(@"the last page lies on its side", ^BOOL {
        CGRect frame = [pageOf(3) accessibilityFrame];
        return elementLabeled(@"3 of 3") && frame.size.width > frame.size.height;
    });
}
