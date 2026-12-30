// Touches made inside the process of an app, with private methods of UIKit, for tests alone.
#import <UIKit/UIKit.h>
#import <dlfcn.h>
#import <mach/mach_time.h>

typedef CFTypeRef HidEvent;

@interface UITouch (Synthesized)
- (void)setWindow:(UIWindow *)window;
- (void)setView:(UIView *)view;
- (void)setTapCount:(NSUInteger)count;
- (void)setTimestamp:(NSTimeInterval)timestamp;
- (void)setPhase:(UITouchPhase)phase;
- (void)_setLocationInWindow:(CGPoint)location resetPrevious:(BOOL)resets;
- (void)_setIsFirstTouchForView:(BOOL)isFirst;
- (void)_setHidEvent:(HidEvent)event;
@end

@interface UIApplication (Synthesized)
- (UIEvent *)_touchesEvent;
@end

@interface UIEvent (Synthesized)
- (void)_clearTouches;
- (void)_addTouch:(UITouch *)touch forDelayedDelivery:(BOOL)isDelayed;
- (void)_setHIDEvent:(HidEvent)event;
@end

static void *hidFunction(const char *name) {
    static void *library;
    if (!library) {
        library = dlopen("/System/Library/Frameworks/IOKit.framework/IOKit", RTLD_NOW);
    }
    void *function = library ? dlsym(library, name) : NULL;
    if (!function) {
        printf("FAILED: IOKit has no %s\n", name);
        exit(1);
    }
    return function;
}

static HidEvent hidEvent(UITouchPhase phase) {
    enum { HAND = 3, RANGE = 1, TOUCH = 2, POSITION = 4 };
    typedef HidEvent (*CreateHand)(CFAllocatorRef, uint64_t, uint32_t, uint32_t, uint32_t, uint32_t,
                                   uint32_t, double, double, double, double, double, Boolean,
                                   Boolean, uint32_t);
    typedef HidEvent (*CreateFinger)(CFAllocatorRef, uint64_t, uint32_t, uint32_t, uint32_t,
                                     double, double, double, double, double, Boolean, Boolean,
                                     uint32_t);
    typedef void (*Append)(HidEvent, HidEvent, uint32_t);
    BOOL isDown = phase != UITouchPhaseEnded && phase != UITouchPhaseCancelled;
    uint32_t mask = phase == UITouchPhaseMoved ? POSITION : RANGE | TOUCH;
    uint64_t now = mach_absolute_time();
    HidEvent hand = ((CreateHand)hidFunction("IOHIDEventCreateDigitizerEvent"))(
        kCFAllocatorDefault, now, HAND, 0, 0, mask, 0, 0, 0, 0, 0, 0, isDown, isDown, 0);
    HidEvent finger = ((CreateFinger)hidFunction("IOHIDEventCreateDigitizerFingerEvent"))(
        kCFAllocatorDefault, now, 1, 2, mask, 0, 0, 0, isDown ? 1 : 0, 0, isDown, isDown, 0);
    ((Append)hidFunction("IOHIDEventAppendEvent"))(hand, finger, 0);
    CFRelease(finger);
    return hand;
}

static void sendTouchOf(UITouch *touch, CGPoint point, UITouchPhase phase, NSTimeInterval time) {
    [touch _setLocationInWindow:point resetPrevious:phase == UITouchPhaseBegan];
    touch.timestamp = time;
    touch.phase = phase;
    HidEvent hid = hidEvent(phase);
    [touch _setHidEvent:hid];
    UIEvent *event = [UIApplication.sharedApplication _touchesEvent];
    [event _clearTouches];
    [event _setHIDEvent:hid];
    [event _addTouch:touch forDelayedDelivery:NO];
    [UIApplication.sharedApplication sendEvent:event];
    CFRelease(hid);
}

static void sendTouch(UITouch *touch, CGPoint point, UITouchPhase phase) {
    sendTouchOf(touch, point, phase, NSProcessInfo.processInfo.systemUptime);
}

static UITouch *newTouch(UIWindow *window, CGPoint point) {
    UITouch *touch = [UITouch new];
    touch.window = window;
    touch.view = [window hitTest:point withEvent:nil];
    touch.tapCount = 1;
    [touch _setIsFirstTouchForView:YES];
    return touch;
}

static UITouch *touchDown(UIWindow *window, CGPoint point) {
    UITouch *touch = newTouch(window, point);
    sendTouch(touch, point, UITouchPhaseBegan);
    return touch;
}

__attribute__((unused)) static void tap(UIWindow *window, CGPoint point) {
    enum { SHORT_TOUCH = 70000 };
    __block UITouch *touch;
    dispatch_sync(dispatch_get_main_queue(), ^{
        touch = touchDown(window, point);
    });
    usleep(SHORT_TOUCH);
    dispatch_sync(dispatch_get_main_queue(), ^{
        sendTouch(touch, point, UITouchPhaseEnded);
    });
}

// The first tap may keep the main thread busy: the second gets there late, but says when it was.
__attribute__((unused)) static void tapTwice(UIWindow *window, CGPoint point) {
    enum { SHORT_TOUCH = 70, PAUSE = 100, ENDS = 4 };
    int times[ENDS] = {0, SHORT_TOUCH, SHORT_TOUCH + PAUSE, 2 * SHORT_TOUCH + PAUSE};
    NSTimeInterval start = NSProcessInfo.processInfo.systemUptime;
    dispatch_time_t first = dispatch_time(DISPATCH_TIME_NOW, 0);
    dispatch_group_t all = dispatch_group_create();
    __block UITouch *touch;
    for (int end = 0; end < ENDS; end++) {
        BOOL isDown = end % 2 == 0;
        NSTimeInterval time = start + times[end] / 1000.0;
        dispatch_time_t due = dispatch_time(first, times[end] * (int64_t)NSEC_PER_MSEC);
        dispatch_group_enter(all);
        dispatch_after(due, dispatch_get_main_queue(), ^{
            touch = isDown ? newTouch(window, point) : touch;
            sendTouchOf(touch, point, isDown ? UITouchPhaseBegan : UITouchPhaseEnded, time);
            dispatch_group_leave(all);
        });
    }
    dispatch_group_wait(all, DISPATCH_TIME_FOREVER);
}

static void dragAfter(int hold, UIWindow *window, CGPoint from, CGPoint to, int rest) {
    enum { STEPS = 12, FRAME = 16000 };
    __block UITouch *touch;
    dispatch_sync(dispatch_get_main_queue(), ^{
        touch = touchDown(window, from);
    });
    usleep(hold);
    for (int step = 1; step <= STEPS + rest; step++) {
        usleep(FRAME);
        dispatch_sync(dispatch_get_main_queue(), ^{
            CGFloat part = MIN((CGFloat)step / STEPS, 1);
            CGPoint point = CGPointMake(from.x + (to.x - from.x) * part,
                                        from.y + (to.y - from.y) * part);
            sendTouch(touch, point, UITouchPhaseMoved);
        });
    }
    dispatch_sync(dispatch_get_main_queue(), ^{
        sendTouch(touch, to, UITouchPhaseEnded);
    });
}

// Moves a finger at an even speed, a step on each frame, and lifts it after resting some frames.
__attribute__((unused)) static void drag(UIWindow *window, CGPoint from, CGPoint to, int rest) {
    dragAfter(0, window, from, to, rest);
}

__attribute__((unused)) static void holdAndDrag(UIWindow *window, CGPoint from, CGPoint to, int rest) {
    enum { HOLD = 700000 };
    dragAfter(HOLD, window, from, to, rest);
}
