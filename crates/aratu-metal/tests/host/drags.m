// Drags in screens of Aratu in the app of `trip.h`, which are for the screen or for what is around it.
#import "trip.h"

@interface UITouch (Edge)
- (void)_setEdgeType:(NSInteger)type;
@end

static UIWindow *window(void) {
    __block UIWindow *found;
    dispatch_sync(dispatch_get_main_queue(), ^{
        found = navigation().view.window;
    });
    return found;
}

static CGPoint inWindow(CGFloat x, CGFloat y) {
    CGSize size = window().bounds.size;
    return CGPointMake(size.width * x, size.height * y);
}

static void swipeFromEdge(void) {
    enum { STEPS = 14, FRAME = 16000, FROM_LEFT_EDGE = 4 };
    CGPoint from = inWindow(0, 0.5), to = inWindow(0.8, 0.5);
    from.x += 2;
    __block UITouch *touch;
    dispatch_sync(dispatch_get_main_queue(), ^{
        touch = newTouch(navigation().view.window, from);
        [touch _setEdgeType:FROM_LEFT_EDGE];
        sendTouch(touch, from, UITouchPhaseBegan);
    });
    for (int step = 1; step <= STEPS; step++) {
        usleep(FRAME);
        dispatch_sync(dispatch_get_main_queue(), ^{
            CGPoint now = CGPointMake(from.x + (to.x - from.x) * step / STEPS, from.y);
            sendTouch(touch, now, UITouchPhaseMoved);
        });
    }
    dispatch_sync(dispatch_get_main_queue(), ^{
        sendTouch(touch, to, UITouchPhaseEnded);
    });
}

static void openNotes(int row) {
    check(@"the notes are opened", ^BOOL {
        chooseRow(row);
        return YES;
    });
    waitUntil(@"they are there", ^BOOL {
        return elementIn(aratuView(), @"New note") != nil && navigation().transitionCoordinator == nil;
    });
}

static void testEdge(void) {
    openNotes(ALL_NOTES);
    waitUntil(@"a note is opened in the app", ^BOOL {
        return elementIn(aratuView(), @"Title") != nil || !activate(aratuView(), @"New note");
    });
    waitUntil(@"its editor is there", ^BOOL { return elementIn(aratuView(), @"Title") != nil; });
    swipeFromEdge();
    waitUntil(@"a swipe from the edge goes back in the app", ^BOOL {
        return elementIn(aratuView(), @"New note") != nil && elementIn(aratuView(), @"Title") == nil;
    });
    check(@"and not out of it", ^BOOL { return isAratu(navigation().topViewController); });
    swipeFromEdge();
    waitForTheList();
}

static void testSheet(void) {
    openNotes(SHEET);
    drag(window(), inWindow(0.5, 0.45), inWindow(0.5, 0.95), 0);
    waitUntil(@"a drag down closes the sheet", ^BOOL {
        return navigation().presentedViewController == nil;
    });
    waitForTheList();
}

static void runTests(void) {
    waitUntil(@"the list of the trip is there", ^BOOL { return table().visibleCells.count > 0; });
    testEdge();
    testSheet();
}
