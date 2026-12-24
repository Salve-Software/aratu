// Tests the `drawing` example from inside its process: a finger that writes gives all of its
// points, and frames show sooner only while it is down.
#import <objc/runtime.h>

#import "app_test.h"
#import "touches.h"

static UITouch *pointBetween;
static id updateLink;
static IMP makeUpdateLink;
static BOOL wantsImmediatePresentation;

static NSArray *coalescedTouches(id event, SEL selector, UITouch *touch) {
    (void)event;
    (void)selector;
    return @[ pointBetween, touch ];
}

static id keepUpdateLink(id class, SEL selector, UIView *view) {
    updateLink = ((id(*)(id, SEL, UIView *))makeUpdateLink)(class, selector, view);
    return updateLink;
}

// The simulator does not keep what it is asked for.
static void keepWish(id link, SEL selector, BOOL isWanted) {
    (void)link;
    (void)selector;
    wantsImmediatePresentation = isWanted;
}

static void replaceMethods(void) {
    Method touches = class_getInstanceMethod(UIEvent.class, @selector(coalescedTouchesForTouch:));
    Class touchesEvent = [[UIApplication.sharedApplication _touchesEvent] class];
    class_replaceMethod(touchesEvent, method_getName(touches), (IMP)coalescedTouches,
                        method_getTypeEncoding(touches));
    Class link = NSClassFromString(@"UIUpdateLink");
    Method make = class_getClassMethod(link, NSSelectorFromString(@"updateLinkForView:"));
    makeUpdateLink = method_setImplementation(make, (IMP)keepUpdateLink);
    SEL wish = NSSelectorFromString(@"setWantsImmediatePresentation:");
    method_setImplementation(class_getInstanceMethod(link, wish), (IMP)keepWish);
}

static BOOL isInkAt(CGPoint point) {
    UIWindow *window = aratuView().window;
    uint8_t pixel[4] = {0};
    CGColorSpaceRef space = CGColorSpaceCreateDeviceRGB();
    CGBitmapInfo layout = (CGBitmapInfo)kCGImageAlphaPremultipliedLast;
    CGContextRef context = CGBitmapContextCreate(pixel, 1, 1, 8, 4, space, layout);
    CGColorSpaceRelease(space);
    CGContextTranslateCTM(context, -point.x, -point.y);
    UIGraphicsPushContext(context);
    [window drawViewHierarchyInRect:window.bounds afterScreenUpdates:YES];
    UIGraphicsPopContext();
    CGContextRelease(context);
    return pixel[3] == 255 && pixel[0] < 100 && pixel[1] < 100;
}

static BOOL showsSooner(void) {
    return wantsImmediatePresentation && [[updateLink valueForKey:@"enabled"] boolValue];
}

static void runTests(void) {
    __block CGRect pad;
    waitUntil(@"there is a place to sign", ^BOOL {
        pad = [elementLabeled(@"Signature") accessibilityFrame];
        return pad.size.width > 200;
    });
    CGPoint start = CGPointMake(CGRectGetMinX(pad) + 40, CGRectGetMinY(pad) + 30);
    CGPoint end = CGPointMake(start.x + 160, start.y);
    CGPoint between = CGPointMake(start.x + 80, start.y + 60);
    __block UITouch *touch;
    dispatch_sync(dispatch_get_main_queue(), ^{
        replaceMethods();
        touch = touchDown(aratuView().window, start);
        pointBetween = [UITouch new];
        pointBetween.window = touch.window;
        pointBetween.view = touch.view;
        pointBetween.timestamp = touch.timestamp;
        [pointBetween _setLocationInWindow:between resetPrevious:YES];
        sendTouch(touch, end, UITouchPhaseMoved);
    });
    check(@"frames show sooner while a finger writes", ^BOOL {
        return showsSooner();
    });
    waitUntil(@"the line goes through each point of the finger", ^BOOL {
        return isInkAt(between);
    });
    dispatch_sync(dispatch_get_main_queue(), ^{
        sendTouch(touch, end, UITouchPhaseEnded);
    });
    check(@"and not once it is lifted", ^BOOL {
        return !showsSooner();
    });
    check(@"it is one line", ^BOOL {
        return [[elementLabeled(@"Signature") accessibilityValue] isEqualToString:@"1 lines"];
    });
}
