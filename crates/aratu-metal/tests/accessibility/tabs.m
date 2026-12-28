// Finds the tabs of the `components` example as VoiceOver does: in a bar, in which it counts them.
#import "../rows_test.h"

static BOOL hasTrait(NSObject *element, UIAccessibilityTraits trait) {
    return (element.accessibilityTraits & trait) != 0;
}

static NSObject *barOf(NSString *tab) {
    return elementLabeled(tab).accessibilityContainer;
}

static void runTests(void) {
    waitUntil(@"the list is open", ^BOOL { return elementLabeled(@"Button") != nil; });
    tap(@"Tabs");
    waitUntil(@"the tabs are there", ^BOOL { return elementLabeled(@"Settings") != nil; });
    reveal(@"Settings");
    check(@"both are in a bar", ^BOOL {
        NSObject *bar = barOf(@"Settings");
        return hasTrait(bar, UIAccessibilityTraitTabBar) && !bar.isAccessibilityElement
            && bar == barOf(@"Notes") && bar.accessibilityElements.count == 2;
    });
    check(@"the first is selected", ^BOOL {
        return hasTrait(elementLabeled(@"Notes"), UIAccessibilityTraitSelected)
            && !hasTrait(elementLabeled(@"Settings"), UIAccessibilityTraitSelected);
    });
    tap(@"Settings");
    waitUntil(@"the second is after a tap", ^BOOL {
        return hasTrait(elementLabeled(@"Settings"), UIAccessibilityTraitSelected)
            && elementLabeled(@"The settings") != nil;
    });
}
