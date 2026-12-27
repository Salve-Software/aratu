// Helpers for tests that tap the rows of a long page, wherever they are on it.
#import "app_test.h"

static BOOL scroll(UIAccessibilityScrollDirection direction) {
    __block BOOL scrolled = NO;
    dispatch_sync(dispatch_get_main_queue(), ^{
        for (id element in aratuView().accessibilityElements) {
            scrolled = scrolled || [element accessibilityScroll:direction];
        }
    });
    usleep(600000);
    return scrolled;
}

// The elements around the screen are told of too, as a screen reader may go to them.
static BOOL isShown(NSString *label) {
    __block BOOL shown = NO;
    dispatch_sync(dispatch_get_main_queue(), ^{
        CGRect frame = [elementLabeled(label) accessibilityFrame];
        shown = !CGRectIsEmpty(frame) && CGRectContainsRect(aratuView().bounds, frame);
    });
    return shown;
}

static void reveal(NSString *label) {
    while (!isShown(label) && scroll(UIAccessibilityScrollDirectionUp)) {
    }
    while (!isShown(label) && scroll(UIAccessibilityScrollDirectionDown)) {
    }
}

__unused static void tap(NSString *label) {
    reveal(label);
    check([label stringByAppendingString:@" can be tapped"], ^BOOL {
        return [elementLabeled(label) accessibilityActivate];
    });
}
