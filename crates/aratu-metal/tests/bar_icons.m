// Looks at the clock over the `samples` example from inside its process: it is light on a dark picture and dark on
// a white page, whatever the phone is.
#import "rows_test.h"

static BOOL isClockLight(void) {
    UIWindow *window = aratuView().window;
    BOOL isDarkPhone = window.traitCollection.userInterfaceStyle == UIUserInterfaceStyleDark;
    switch (window.windowScene.statusBarManager.statusBarStyle) {
        case UIStatusBarStyleLightContent:
            return YES;
        case UIStatusBarStyleDarkContent:
            return NO;
        default:
            return isDarkPhone;
    }
}

static BOOL isPageOpen(void) {
    UIAccessibilityElement *first = elementLabeled(@"Today");
    return first && CGRectContainsRect(aratuView().bounds, first.accessibilityFrame);
}

static void setAppearance(UIUserInterfaceStyle style) {
    dispatch_sync(dispatch_get_main_queue(), ^{
        aratuView().window.overrideUserInterfaceStyle = style;
    });
}

static void runTests(void) {
    waitUntil(@"the list is open", ^BOOL { return elementLabeled(@"Rows") != nil; });
    setAppearance(UIUserInterfaceStyleLight);
    waitUntil(@"the clock is dark on a white page", ^BOOL { return !isClockLight(); });
    tap(@"Header");
    waitUntil(@"and light on a dark picture", ^BOOL { return isClockLight(); });
    waitUntil(@"the page has come in", ^BOOL { return isPageOpen(); });
    scroll(UIAccessibilityScrollDirectionDown);
    waitUntil(@"it is dark again as the picture is gone", ^BOOL { return !isClockLight(); });
    setAppearance(UIUserInterfaceStyleDark);
    waitUntil(@"and light on a dark phone", ^BOOL { return isClockLight(); });
    scroll(UIAccessibilityScrollDirectionUp);
    setAppearance(UIUserInterfaceStyleLight);
    waitUntil(@"the picture has a light one on a light phone too",
              ^BOOL { return isClockLight(); });
}
