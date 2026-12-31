// Tests the `samples` example from inside its process: a button over the keyboard goes to its place in no
// other way than straight, as it is drawn in each frame. A keyboard for numbers has a bar with the return
// key that it lacks, and one for a password a row that UIKit brings a moment after the keys.
#import "app_test.h"
#import "touches.h"

enum { MOST_FRAMES = 1200, SLIDE = 1000000, REST = 40, LEAST_KEYBOARD = 100 };

static CGFloat drawn[MOST_FRAMES];
static CGFloat bars[MOST_FRAMES];
static CGFloat guides[MOST_FRAMES];
static int frameCount;
static NSString *button;
static UIView *lastBar;
static UIView *atGuide;
static CGFloat rest, room;
static int lastMove;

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

// Of the bar as it is on the screen. The guide of UIKit begins and ends as high as the bar, and not under
// the screen.
static CGFloat topOfBar(void) {
    lastBar = focused().inputAccessoryView ?: lastBar;
    BOOL isSeen = lastBar.window && !lastBar.hidden;
    CALayer *bar = isSeen ? lastBar.layer.presentationLayer : nil;
    CALayer *over = lastBar.window.layer.presentationLayer;
    return bar && over ? CGRectGetMinY([bar convertRect:bar.bounds toLayer:over]) : CGFLOAT_MAX;
}

@implementation Recorder
- (void)step:(__unused CADisplayLink *)refresh {
    CALayer *shown = layerAt(aratuView().layer, frameOf(button)).presentationLayer;
    CALayer *whole = aratuView().layer.presentationLayer;
    if (shown && whole && frameCount < MOST_FRAMES) {
        drawn[frameCount] = CGRectGetMaxY([shown convertRect:shown.bounds toLayer:whole]);
        guides[frameCount] = CGRectGetMinY(atGuide.layer.presentationLayer.frame);
        bars[frameCount] = topOfBar();
        int before = MAX(frameCount - 1, 0);
        if (drawn[frameCount] != drawn[before] || guides[frameCount] != guides[before]) {
            lastMove = frameCount;
        }
        frameCount++;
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

static UIBarButtonItem *key(void) {
    return ((UIToolbar *)focused().inputAccessoryView).items.lastObject;
}

static UIView *hitInBar(CGFloat part) {
    UIView *bar = focused().inputAccessoryView;
    CGRect place = [bar convertRect:bar.bounds toView:nil];
    CGFloat x = CGRectGetMinX(place) + CGRectGetWidth(place) * part;
    return [bar.window hitTest:CGPointMake(x, CGRectGetMidY(place)) withEvent:nil];
}

static void pressKey(void) {
    dispatch_sync(dispatch_get_main_queue(), ^{
        UIBarButtonItem *item = key();
        [UIApplication.sharedApplication sendAction:item.action to:item.target from:item forEvent:nil];
    });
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

static BOOL isNeverUnderTheBar(void) {
    for (int frame = 0; frame < frameCount; frame++) {
        if (drawn[frame] > bars[frame] + 1) {
            printf("in frame %d at %.1f, with the bar at %.1f\n", frame, drawn[frame], bars[frame]);
            return NO;
        }
    }
    return YES;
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

// A keyboard may take seconds to come on a busy Mac, and what is over its keys comes after it.
static void waitForKeyboard(BOOL isWanted) {
    waitUntil(isWanted ? @"there is a keyboard" : @"there is no keyboard", ^BOOL {
        CGFloat height = CGRectGetHeight(aratuView().bounds) - guides[MAX(frameCount - 1, 0)];
        return (height > LEAST_KEYBOARD) == isWanted;
    });
    usleep(SLIDE);
    waitUntil(@"which rests", ^BOOL { return frameCount - lastMove > REST; });
}

static void go(NSString *what, void (^act)(void), BOOL endsWithKeyboard) {
    __block CADisplayLink *refresh;
    dispatch_sync(dispatch_get_main_queue(), ^{
        frameCount = lastMove = 0;
        refresh = [CADisplayLink displayLinkWithTarget:[Recorder new] selector:@selector(step:)];
        [refresh addToRunLoop:NSRunLoop.mainRunLoop forMode:NSRunLoopCommonModes];
    });
    usleep(100000);
    act();
    waitForKeyboard(endsWithKeyboard);
    check(what, ^BOOL {
        [refresh invalidate];
        CGFloat end = endsWithKeyboard ? keyboardTop() - room : rest;
        return isStraight() && isNeverUnderTheBar() && fabs(drawn[frameCount - 1] - end) < 1;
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

static void testBar(void) {
    openPage(@"Form", @"Pages", @"Save");
    go(@"a button comes up with the keyboard for a text", ^{ touch(@"Title"); }, YES);
    check(@"which has no bar", ^BOOL { return focused() && !focused().inputAccessoryView; });
    go(@"it goes straight to its place over the bar", ^{ touch(@"Pages"); }, YES);
    check(@"with the word for the last field", ^BOOL { return [key().title isEqualToString:@"Done"]; });
    check(@"a finger beside its key goes to what shows through it", ^BOOL {
        BOOL isClear = NSClassFromString(@"UIGlassEffect") != nil;
        UIView *bar = focused().inputAccessoryView;
        UIView *beside = hitInBar(0.2);
        BOOL isRight = isClear ? !beside : [beside isDescendantOfView:bar];
        return isRight && [hitInBar(0.85) isDescendantOfView:bar];
    });
    check(@"which is a part of the keyboard", ^BOOL {
        UIView *bar = focused().inputAccessoryView;
        CGRect place = [bar convertRect:bar.bounds toView:nil];
        return fabs(CGRectGetMinY(place) - keyboardTop()) < 1 && CGRectGetHeight(place) >= 44;
    });
    go(@"it goes straight back", ^{ touch(@"Title"); }, YES);
    go(@"and comes again by the return key", ^{ pressReturn(); }, YES);
    go(@"the key of the bar ends the last field", ^{ pressKey(); }, NO);
    check(@"which is left", ^BOOL { return !focused(); });
    go(@"a keyboard comes with its bar at once", ^{ touch(@"Pages"); }, YES);
    go(@"and leaves with it", ^{ pressKey(); }, NO);
}

static void testRow(void) {
    openPage(@"Sign in", @"Password", @"Sign in");
    go(@"a button comes up with the keyboard for a user name", ^{ touch(@"Email"); }, YES);
    check(@"with it in every frame", ^BOOL { return isWithTheGuide(); });
    go(@"it stays as that for a password comes", ^{ pressReturn(); }, YES);
    go(@"and as the other one comes back", ^{ touch(@"Email"); }, YES);
    go(@"it leaves with the keyboard", ^{ touch(@"Password"); pressReturn(); }, NO);

    openPage(@"I am new here", @"New password", @"Sign up");
    go(@"that for a new password is higher", ^{ touch(@"New password"); }, YES);
    check(@"with it in every frame", ^BOOL { return isWithTheGuide(); });
    go(@"and that for its user name has no row", ^{ touch(@"Email"); }, YES);
    check(@"with it in every frame", ^BOOL { return isWithTheGuide(); });
}

static void runTests(void) {
    waitUntil(@"the app is open", ^BOOL { return aratuView() != nil; });
    dispatch_sync(dispatch_get_main_queue(), ^{ followGuide(); });
    testBar();
    dispatch_sync(dispatch_get_main_queue(), ^{ [elementLabeled(@"Back") accessibilityActivate]; });
    testRow();
}
