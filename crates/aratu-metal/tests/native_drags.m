// Tests the `views` example from inside its process: who moves when a drag starts on a native view.
#import <WebKit/WebKit.h>

#import "app_test.h"
#import "touches.h"

static const int STILL = 12;
static const CGFloat DRAGGED = 100;

static UIView *viewOf(Class class, int index) {
    __block int left = index;
    return findView(aratuView(), ^BOOL(UIView *view) {
        return [view isKindOfClass:class] && left-- == 0;
    });
}

static CGRect frameOf(UIView *view) {
    return [view convertRect:view.bounds toView:nil];
}

static WKWebView *page(int index) {
    return (WKWebView *)viewOf(WKWebView.class, index);
}

static UISlider *slider(void) {
    return (UISlider *)viewOf(UISlider.class, 0);
}

static CGFloat onMain(CGFloat (^read)(void)) {
    __block CGFloat value;
    dispatch_sync(dispatch_get_main_queue(), ^{
        value = read();
    });
    return value;
}

static CGFloat listPosition(void) {
    return onMain(^CGFloat {
        return -frameOf(slider()).origin.y;
    });
}

static CGFloat pagePosition(void) {
    return onMain(^CGFloat {
        return page(1).scrollView.contentOffset.y;
    });
}

static void dragFrom(CGRect (^area)(void), CGFloat across, CGFloat down, int rest) {
    __block CGPoint from;
    __block UIWindow *window;
    dispatch_sync(dispatch_get_main_queue(), ^{
        window = aratuView().window;
        from = CGPointMake(CGRectGetMidX(area()), CGRectGetMidY(area()));
    });
    drag(window, from, CGPointMake(from.x + across, from.y + down), rest);
    usleep(200000);
}

static void expect(NSString *what, CGFloat moved, CGFloat least, CGFloat most) {
    check([NSString stringWithFormat:@"%@ (%.1f)", what, moved], ^BOOL {
        return moved >= least && moved <= most;
    });
}

static void runTests(void) {
    CGRect (^shortPage)(void) = ^{ return frameOf(page(0)); };
    CGRect (^longPage)(void) = ^{ return frameOf(page(1)); };
    CGRect (^volume)(void) = ^{ return frameOf(slider()); };
    CGRect (^label)(void) = ^{ return frameOf(viewOf(UILabel.class, 0)); };
    waitUntil(@"the pages are loaded", ^BOOL {
        return page(1) && !page(1).isLoading && page(1).scrollView.contentSize.height > 500;
    });

    CGFloat start = listPosition();
    dragFrom(shortPage, 0, -DRAGGED, STILL);
    CGFloat moved = listPosition() - start;
    expect(@"the list follows a drag from a page that fits", moved, 80, DRAGGED);
    dragFrom(shortPage, 0, DRAGGED, STILL);
    expect(@"and the way back", listPosition() - start, -0.5, 0.5);

    dragFrom(longPage, 0, -DRAGGED, STILL);
    expect(@"a longer page scrolls by itself", pagePosition(), 80, DRAGGED);
    expect(@"and the list stays", listPosition() - start, 0, 0);
    dragFrom(longPage, 0, 2 * DRAGGED, STILL);
    dragFrom(shortPage, 0, -DRAGGED, STILL);
    CGFloat before = listPosition();
    dragFrom(longPage, 0, DRAGGED, STILL);
    expect(@"at its top, a drag down moves the list", listPosition() - before, -DRAGGED, -80);

    CGFloat place = listPosition();
    dispatch_sync(dispatch_get_main_queue(), ^{
        slider().value = 0.5;
    });
    usleep(200000);
    dragFrom(volume, DRAGGED, 0, STILL);
    expect(@"a drag along a slider moves it", onMain(^CGFloat { return slider().value; }), 0.7, 0.9);
    expect(@"and not the list", listPosition() - place, 0, 0);
    dragFrom(volume, 0, -DRAGGED, STILL);
    expect(@"a drag across it moves the list", listPosition() - place, 80, DRAGGED);
    dragFrom(volume, 0, DRAGGED, STILL);

    dragFrom(label, 0, 0, 0);
    waitUntil(@"a tap on a label is one on what is around it", ^BOOL {
        return elementLabeled(@"Tapped 1 times") != nil;
    });

    dragFrom(shortPage, 0, -DRAGGED, 0);
    sleep(3);
    check(@"a page is reached again after the list glided to a stop", ^BOOL {
        CGRect frame = longPage();
        CGPoint center = CGPointMake(CGRectGetMidX(frame), CGRectGetMidY(frame));
        UIView *hit = [aratuView().window hitTest:center withEvent:nil];
        return [hit isDescendantOfView:page(1)];
    });
}
