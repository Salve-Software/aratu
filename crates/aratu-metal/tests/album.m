// Tests the grid of the `samples` example from inside its process: its photos are squares side by side, a
// month takes the line above them and stays at the top, and a new photo has the others make room.
#import "app_test.h"
#import "touches.h"

static NSArray<NSObject *> *elementsWith(UIAccessibilityTraits trait) {
    NSPredicate *has = [NSPredicate predicateWithBlock:^BOOL(NSObject *element, NSDictionary *_) {
        return (element.accessibilityTraits & trait) == trait;
    }];
    return [elementsIn(aratuView()) filteredArrayUsingPredicate:has];
}

static NSArray<NSObject *> *photos(void) {
    return elementsWith(UIAccessibilityTraitImage);
}

static NSObject *firstMonth(void) {
    for (NSObject *header in elementsWith(UIAccessibilityTraitHeader)) {
        if (![header.accessibilityLabel isEqual:@"Album"]) {
            return header;
        }
    }
    return nil;
}

static void runTests(void) {
    waitUntil(@"the samples are there", ^BOOL { return elementLabeled(@"Album") != nil; });
    check(@"the album opens", ^BOOL { return [elementLabeled(@"Album") accessibilityActivate]; });
    waitUntil(@"the photos are there", ^BOOL { return photos().count > 9; });
    usleep(600000);
    __block UIWindow *window;
    __block CGRect first, second;
    __block CGFloat top;
    __block NSString *month;
    dispatch_sync(dispatch_get_main_queue(), ^{
        window = aratuView().window;
        first = photos()[0].accessibilityFrame;
        second = photos()[1].accessibilityFrame;
        top = CGRectGetMinY(firstMonth().accessibilityFrame);
        month = firstMonth().accessibilityLabel;
    });
    check(@"a photo is a square", ^BOOL { return fabs(first.size.width - first.size.height) < 0.5; });
    check(@"the next one is beside it", ^BOOL {
        CGFloat gap = CGRectGetMinX(second) - CGRectGetMaxX(first);
        return CGRectGetMinY(second) == CGRectGetMinY(first) && fabs(gap - 3) < 0.5;
    });
    check(@"their month is above them", ^BOOL { return top < CGRectGetMinY(first); });

    check(@"a photo is taken", ^BOOL {
        return [elementLabeled(@"Take a photo") accessibilityActivate];
    });
    waitUntil(@"it is the first, and the others are one further", ^BOOL {
        return CGRectEqualToRect(photos()[0].accessibilityFrame, first)
            && [photos()[1].accessibilityLabel isEqual:photos()[0].accessibilityLabel];
    });

    CGPoint middle = CGPointMake(CGRectGetMidX(window.bounds), CGRectGetMidY(window.bounds));
    for (int swipe = 0; swipe < 3; swipe++) {
        CGPoint end = CGPointMake(middle.x, middle.y - 300);
        drag(window, CGPointMake(middle.x, middle.y + 200), end, 0);
        usleep(1500000);
    }
    check(@"another month is at the top, or pushed out by the next one", ^BOOL {
        NSObject *now = firstMonth();
        CGFloat place = CGRectGetMinY(now.accessibilityFrame);
        return ![now.accessibilityLabel isEqual:month] && place < top + 0.5;
    });
}
