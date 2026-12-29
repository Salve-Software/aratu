// Asks the `services` example for its elements in the middle of a call of the app, as a native
// module may that the app calls.
#import "../rows_test.h"
#import <objc/runtime.h>

static NSInteger countDuringCall = -1;

static void readElementsAsItVibrates(void) {
    Method vibrate =
        class_getInstanceMethod(UIImpactFeedbackGenerator.class, @selector(impactOccurred));
    method_setImplementation(vibrate, imp_implementationWithBlock(^(__unused id generator) {
        countDuringCall = (NSInteger)aratuView().accessibilityElements.count;
    }));
}

static void runTests(void) {
    waitUntil(@"the app is open", ^BOOL { return elementLabeled(@"Notify now") != nil; });
    reveal(@"Light");
    check(@"it vibrates as something has changed", ^BOOL {
        readElementsAsItVibrates();
        UIAccessibilityElement *light = elementLabeled(@"Light");
        return [elementLabeled(@"A choice") accessibilityActivate] && [light accessibilityActivate];
    });
    waitUntil(@"no element is told of during the call", ^BOOL { return countDuringCall == 0; });
    waitUntil(@"and all of them after it", ^BOOL { return elementLabeled(@"Light") != nil; });
}
