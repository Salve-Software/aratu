// Tests the settings of the `components` example from inside its process: the app is light or dark as
// it is told, with the menus, the keyboard and the bars of the system over it.
#import "app_test.h"

static UIWindow *window(void) {
    return aratuView().window;
}

static UIUserInterfaceStyle styleOf(id<UITraitEnvironment> thing) {
    return thing.traitCollection.userInterfaceStyle;
}

static BOOL looks(UIUserInterfaceStyle style) {
    int brightness = brightnessAt(CGPointMake(4, CGRectGetMidY(aratuView().bounds)));
    BOOL isDrawn = style == UIUserInterfaceStyleDark ? brightness < 60 : brightness > 200;
    return isDrawn && styleOf(aratuView()) == style
        && styleOf(window().rootViewController) == style;
}

static void choose(NSString *name) {
    waitUntil([@"there is a choice of " stringByAppendingString:name], ^BOOL {
        return [elementLabeled(name) accessibilityActivate];
    });
}

static BOOL openSettings(void) {
    UIAccessibilityElement *settings = elementLabeled(@"A page of settings");
    if (settings && CGRectContainsRect(aratuView().bounds, settings.accessibilityFrame)) {
        return [settings accessibilityActivate];
    }
    UIAccessibilityElement *row = elementLabeled(@"Dates") ?: elementLabeled(@"Actions");
    [(row ?: settings) accessibilityScroll:UIAccessibilityScrollDirectionDown];
    return NO;
}

static void runTests(void) {
    waitUntil(@"the settings open", ^BOOL { return openSettings(); });
    waitUntil(@"the app follows the system at first", ^BOOL {
        UIUserInterfaceStyle style = window().overrideUserInterfaceStyle;
        return elementLabeled(@"System") && style == UIUserInterfaceStyleUnspecified;
    });
    choose(@"Dark");
    waitUntil(@"the app and what comes over it are dark", ^BOOL {
        return looks(UIUserInterfaceStyleDark);
    });
    choose(@"Light");
    waitUntil(@"and light", ^BOOL { return looks(UIUserInterfaceStyleLight); });
    choose(@"System");
    waitUntil(@"and as the system again", ^BOOL {
        return window().overrideUserInterfaceStyle == UIUserInterfaceStyleUnspecified;
    });
}
