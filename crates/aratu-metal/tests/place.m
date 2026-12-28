// Follows the phone in the `services` example, while the simulator moves it along a street.
#import "rows_test.h"

static UIAccessibilityElement *elementWith(NSString *part) {
    for (id element in elementsIn(aratuView())) {
        if ([[element accessibilityLabel] containsString:part]) {
            return element;
        }
    }
    return nil;
}

static void runTests(void) {
    waitUntil(@"the app is open", ^BOOL { return elementLabeled(@"Notify now") != nil; });
    reveal(@"Where am I?");
    check(@"the place is allowed", ^BOOL {
        return elementLabeled(@"Use the place, Allowed") != nil;
    });
    tap(@"Where am I?");
    waitUntil(@"the place is told", ^BOOL { return elementWith(@", -48.5480, to ") != nil; });
    check(@"which is on the street", ^BOOL {
        return [elementWith(@", -48.5480, to ").accessibilityLabel hasPrefix:@"At -27."];
    });
    tap(@"Follow the phone");
    waitUntil(@"the phone is on its way", ^BOOL {
        return elementWith(@" meters away").accessibilityLabel.intValue > 60;
    });
}
