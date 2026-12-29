// Tests the `samples` example from inside its process: a button over the keyboard goes to its place in no
// other way than straight, as it is drawn in each frame. A keyboard for a password has a row that UIKit
// brings a moment after the keys.
#import "app_test.h"
#import "touches.h"

enum { MOST_FRAMES = 300, SLIDE = 1000000 };

static CGFloat drawn[MOST_FRAMES];
static CGFloat guides[MOST_FRAMES];
static int frameCount;
static NSString *button;
static UIView *atGuide;
static CGFloat rest, room;

@interface Recorder : NSObject
@end

static CGFloat keyboardTop(void) {
    [aratuView() layoutIfNeeded];
    return CGRectGetMinY(aratuView().keyboardLayoutGuide.layoutFrame);
}

static CGRect frameOf(NSString *label) {
    return [elementLabeled(label) accessibilityFrame];
}

static CALayer *layerAt(CALayer *layer, CGRect place) {
    CGRect own = [layer convertRect:layer.bounds toLayer:aratuView().layer];
    if (CGRectContainsRect(CGRectInset(place, -1, -1), own) && CGRectGetHeight(own) > 40) {
        return layer;
    }
    for (CALayer *inside in layer.sublayers) {
        CALayer *found = layerAt(inside, place);
        if (found) {
            return found;
        }
    }
    return nil;
}

static UITextField *focused(void) {
    return (UITextField *)findView(aratuView(), ^BOOL(UIView *view) { return view.isFirstResponder; });
}

@implementation Recorder
- (void)step:(__unused CADisplayLink *)refresh {
    CALayer *shown = layerAt(aratuView().layer, frameOf(button)).presentationLayer;
    CALayer *whole = aratuView().layer.presentationLayer;
    if (shown && whole && frameCount < MOST_FRAMES) {
        drawn[frameCount] = CGRectGetMaxY([shown convertRect:shown.bounds toLayer:whole]);
        guides[frameCount++] = CGRectGetMinY(atGuide.layer.presentationLayer.frame);
    }
}
@end

static void followGuide(void) {
    UIView *view = aratuView();
    atGuide = [UIView new];
    atGuide.translatesAutoresizingMaskIntoConstraints = NO;
    [view addSubview:atGuide];
    UILayoutGuide *guide = view.keyboardLayoutGuide;
    [atGuide.topAnchor constraintEqualToAnchor:guide.topAnchor].active = YES;
    [atGuide.bottomAnchor constraintEqualToAnchor:view.bottomAnchor].active = YES;
}

static void pressReturn(void) {
    dispatch_sync(dispatch_get_main_queue(), ^{
        [focused().delegate textFieldShouldReturn:focused()];
    });
}

static void touch(NSString *label) {
    __block CGRect frame;
    __block UIWindow *window;
    dispatch_sync(dispatch_get_main_queue(), ^{
        frame = frameOf(label);
        window = aratuView().window;
    });
    tap(window, CGPointMake(CGRectGetMinX(frame) + 40, CGRectGetMidY(frame)));
}

static BOOL isWithTheGuide(void) {
    CGFloat room = guides[frameCount - 1] - drawn[frameCount - 1];
    for (int frame = 0; frame < frameCount; frame++) {
        if (fabs(guides[frame] - drawn[frame] - room) > 1) {
            printf("in frame %d at %.1f, with the guide at %.1f\n", frame, drawn[frame], guides[frame]);
            return NO;
        }
    }
    return YES;
}

static BOOL isStraight(void) {
    CGFloat from = drawn[0], to = drawn[frameCount - 1], way = to < from ? -1 : 1;
    for (int frame = 1; frame < frameCount; frame++) {
        BOOL isBack = (drawn[frame] - drawn[frame - 1]) * way < -1;
        BOOL isBeyond = (drawn[frame] - from) * way < -1 || (to - drawn[frame]) * way < -1;
        if (isBack || isBeyond) {
            printf("in frame %d at %.1f, on the way from %.1f to %.1f\n", frame, drawn[frame], from, to);
            return NO;
        }
    }
    return YES;
}

static void go(NSString *what, void (^act)(void), CGFloat (^end)(void)) {
    __block CADisplayLink *refresh;
    dispatch_sync(dispatch_get_main_queue(), ^{
        frameCount = 0;
        refresh = [CADisplayLink displayLinkWithTarget:[Recorder new] selector:@selector(step:)];
        [refresh addToRunLoop:NSRunLoop.mainRunLoop forMode:NSRunLoopCommonModes];
    });
    usleep(100000);
    act();
    usleep(SLIDE);
    check(what, ^BOOL {
        [refresh invalidate];
        return isStraight() && fabs(drawn[frameCount - 1] - end()) < 1;
    });
}

static void openPage(NSString *name, NSString *field, NSString *over) {
    waitUntil([@"there is " stringByAppendingString:name], ^BOOL { return elementLabeled(name) != nil; });
    dispatch_sync(dispatch_get_main_queue(), ^{ [elementLabeled(name) accessibilityActivate]; });
    NSString *opens = [@"it opens a page with the field " stringByAppendingString:field];
    waitUntil(opens, ^BOOL { return elementLabeled(field) != nil; });
    usleep(SLIDE);
    dispatch_sync(dispatch_get_main_queue(), ^{
        button = over;
        rest = CGRectGetMaxY(frameOf(button));
        room = keyboardTop() - rest;
    });
}

static void testRow(void) {
    CGFloat (^overKeyboard)(void) = ^CGFloat { return keyboardTop() - room; };
    openPage(@"Sign in", @"Password", @"Sign in");
    go(@"a button comes up with the keyboard for a user name", ^{ touch(@"Email"); }, overKeyboard);
    check(@"with it in every frame", ^BOOL { return isWithTheGuide(); });
    go(@"it stays as that for a password comes", ^{ pressReturn(); }, overKeyboard);
    go(@"and as the other one comes back", ^{ touch(@"Email"); }, overKeyboard);
    go(@"it leaves with the keyboard", ^{ touch(@"Password"); pressReturn(); }, ^CGFloat { return rest; });

    openPage(@"I am new here", @"New password", @"Sign up");
    go(@"that for a new password is higher", ^{ touch(@"New password"); }, overKeyboard);
    check(@"with it in every frame", ^BOOL { return isWithTheGuide(); });
    go(@"and that for its user name has no row", ^{ touch(@"Email"); }, overKeyboard);
    check(@"with it in every frame", ^BOOL { return isWithTheGuide(); });
}

static void runTests(void) {
    waitUntil(@"the app is open", ^BOOL { return aratuView() != nil; });
    dispatch_sync(dispatch_get_main_queue(), ^{ followGuide(); });
    testRow();
}
