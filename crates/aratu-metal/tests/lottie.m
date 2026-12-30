// Tests the `Crossing` of the `samples` example from inside its process: Core Animation moves the boat of
// a Lottie file and draws the check mark of another one while the app sleeps, and at its end nothing moves.
#import "rows_test.h"
#import <sys/resource.h>

static void addMoving(CALayer *layer, NSMutableArray<CAAnimation *> *found) {
    for (NSString *key in layer.animationKeys) {
        [found addObject:[layer animationForKey:key]];
    }
    for (CALayer *child in layer.sublayers) {
        addMoving(child, found);
    }
}

static NSArray<CAAnimation *> *moving(void) {
    NSMutableArray<CAAnimation *> *found = [NSMutableArray array];
    addMoving(aratuView().layer, found);
    return found;
}

static BOOL isDrawingShapes(void) {
    for (CAAnimation *animation in moving()) {
        BOOL hasPath = [animation isKindOfClass:CAPropertyAnimation.class]
            && [((CAPropertyAnimation *)animation).keyPath isEqualToString:@"path"];
        if (hasPath) {
            return YES;
        }
    }
    return NO;
}

static double busySeconds(void) {
    struct rusage usage;
    getrusage(RUSAGE_SELF, &usage);
    return usage.ru_utime.tv_sec + usage.ru_stime.tv_sec
        + (usage.ru_utime.tv_usec + usage.ru_stime.tv_usec) / 1e6;
}

static void runTests(void) {
    waitUntil(@"the samples are there", ^BOOL { return elementLabeled(@"Rows") != nil; });
    tap(@"Crossing");
    waitUntil(@"its screen opens", ^BOOL { return elementLabeled(@"Send") != nil; });
    waitUntil(@"the boat waits", ^BOOL { return moving().count == 0; });
    tap(@"Send");
    waitUntil(@"the boat, its sail and the sea move", ^BOOL { return moving().count >= 3; });
    check(@"again and again", ^BOOL {
        for (CAAnimation *animation in moving()) {
            if (animation.repeatCount != INFINITY) {
                return NO;
            }
        }
        return YES;
    });
    double before = busySeconds();
    usleep(800000);
    double busy = busySeconds() - before;
    check(@"the app sleeps meanwhile", ^BOOL { return busy < 0.04; });
    waitUntil(@"the check mark is there", ^BOOL { return elementLabeled(@"Sent") != nil; });
    waitUntil(@"Core Animation draws it", ^BOOL { return isDrawingShapes(); });
    waitUntil(@"it stands still at its end", ^BOOL { return moving().count == 0; });
    check(@"white on its disc", ^BOOL {
        CGRect frame = elementLabeled(@"Sent").accessibilityFrame;
        CGPoint tick = CGPointMake(CGRectGetMinX(frame) + frame.size.width * 43 / 96,
                                   CGRectGetMinY(frame) + frame.size.height * 62 / 96);
        CGPoint disc = CGPointMake(tick.x, CGRectGetMinY(frame) + frame.size.height * 20 / 96);
        return brightnessAt(tick) > brightnessAt(disc) + 60;
    });
}
