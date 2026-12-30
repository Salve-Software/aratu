// Tests the `Board` of the `samples` example from inside its process: a job that is held goes to the next
// list, to the last one, which the board scrolls to, and to the trash.
#import "app_test.h"
#import "touches.h"

static CGRect placeOf(NSString *job) {
    __block CGRect place = CGRectNull;
    waitUntil([job stringByAppendingString:@" is there"], ^BOOL {
        return elementLabeled(job) != nil;
    });
    dispatch_sync(dispatch_get_main_queue(), ^{
        place = [elementLabeled(job) accessibilityFrame];
    });
    return place;
}

static CGPoint middleOf(CGRect place) {
    return CGPointMake(CGRectGetMidX(place), CGRectGetMidY(place));
}

static void take(NSString *job, CGPoint to, int rest) {
    __block UIWindow *window;
    dispatch_sync(dispatch_get_main_queue(), ^{
        window = aratuView().window;
    });
    holdAndDrag(window, middleOf(placeOf(job)), to, rest);
    usleep(1000000);
}

static void runTests(void) {
    waitUntil(@"the samples are there", ^BOOL { return elementLabeled(@"Board") != nil; });
    check(@"the board opens", ^BOOL { return [elementLabeled(@"Board") accessibilityActivate]; });
    CGRect hull = placeOf(@"Paint the hull");
    usleep(600000);
    CGRect winch = placeOf(@"Oil the winch");
    check(@"the winch is in the next list", ^BOOL {
        return CGRectGetMinX(winch) > CGRectGetMaxX(hull);
    });

    take(@"Paint the hull", CGPointMake(CGRectGetMinX(winch) + 40, CGRectGetMidY(winch)), 0);
    CGRect moved = placeOf(@"Paint the hull");
    check(@"the hull is in that list too", ^BOOL {
        return CGRectGetMinX(moved) == CGRectGetMinX(winch);
    });

    CGRect sail = placeOf(@"Mend the sail");
    __block CGSize screen;
    dispatch_sync(dispatch_get_main_queue(), ^{
        screen = aratuView().bounds.size;
    });
    take(@"Mend the sail", CGPointMake(screen.width - 12, CGRectGetMidY(sail) + 6), 90);
    CGRect deck = placeOf(@"Tar the deck");
    sail = placeOf(@"Mend the sail");
    check(@"the sail is over the deck, in the last list", ^BOOL {
        return CGRectGetMinX(sail) == CGRectGetMinX(deck)
            && CGRectGetMaxY(sail) <= CGRectGetMinY(deck);
    });

    take(@"Tar the deck", CGPointMake(screen.width / 2, screen.height - 90), 12);
    waitUntil(@"the deck is thrown away", ^BOOL { return elementLabeled(@"Tar the deck") == nil; });
    check(@"and the sail is not", ^BOOL { return elementLabeled(@"Mend the sail") != nil; });
}
