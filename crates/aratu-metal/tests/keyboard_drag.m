// Tests the `chat` example from inside its process: a finger drags the messages into the keyboard.
#import "app_test.h"
#import "touches.h"

static const CGFloat PADDING = 6;
static const CGFloat START = 300;
static const int FRAME = 16000;
static const int STILL = 20;
static const int SLIDE = 700000;

static CGFloat keyboardTop(void) {
    [aratuView() layoutIfNeeded];
    return CGRectGetMinY(aratuView().keyboardLayoutGuide.layoutFrame);
}

static CGFloat fieldBottom(void) {
    return CGRectGetMaxY([elementLabeled(@"Message") accessibilityFrame]);
}

static BOOL isFieldOverKeyboard(void) {
    return fabs(keyboardTop() - fieldBottom() - PADDING) < 1;
}

static BOOL isKeyboardAt(CGFloat top) {
    return fabs(keyboardTop() - top) < 1 && isFieldOverKeyboard();
}

// iOS 18 takes the focus once the keyboard is gone, and until then a touch in the field brings nothing.
static BOOL hasFocus(void) {
    return findView(aratuView(), ^BOOL(UIView *view) {
        return view.isFirstResponder;
    }) != nil;
}

static void openKeyboard(CGFloat rest) {
    __block CGPoint field;
    __block UIWindow *window;
    dispatch_sync(dispatch_get_main_queue(), ^{
        window = aratuView().window;
        CGRect frame = [elementLabeled(@"Message") accessibilityFrame];
        field = CGPointMake(CGRectGetMidX(frame), CGRectGetMidY(frame));
    });
    tap(window, field);
    waitUntil(@"the keyboard is up, under the field", ^BOOL {
        return keyboardTop() < rest - 200 && isFieldOverKeyboard();
    });
}

static void dragInto(CGFloat end, int rest) {
    enum { STEPS = 20 };
    __block UITouch *touch;
    __block int apart = 0;
    __block CGFloat top;
    dispatch_sync(dispatch_get_main_queue(), ^{
        top = keyboardTop();
        touch = touchDown(aratuView().window, CGPointMake(200, START));
    });
    for (int step = 1; step <= STEPS + rest; step++) {
        usleep(FRAME);
        dispatch_sync(dispatch_get_main_queue(), ^{
            CGFloat y = START + (end - START) * MIN(step, STEPS) / STEPS;
            sendTouch(touch, CGPointMake(200, y), UITouchPhaseMoved);
            apart += !isFieldOverKeyboard();
        });
    }
    check(@"the keyboard goes down under the finger, and the field with it", ^BOOL {
        return apart == 0 && keyboardTop() > top + 50;
    });
    dispatch_sync(dispatch_get_main_queue(), ^{
        sendTouch(touch, CGPointMake(200, end), UITouchPhaseEnded);
    });
}

static void runTests(void) {
    __block CGFloat rest, top;
    waitUntil(@"the chat is open", ^BOOL {
        rest = keyboardTop();
        return elementLabeled(@"Message") != nil;
    });
    openKeyboard(rest);
    dispatch_sync(dispatch_get_main_queue(), ^{
        top = keyboardTop();
    });

    dragInto(top + 40, STILL);
    waitUntil(@"let go at rest near its top, it comes back", ^BOOL {
        return isKeyboardAt(top);
    });
    usleep(SLIDE);

    dragInto(top + 200, 0);
    waitUntil(@"let go on its way down, it leaves", ^BOOL {
        return isKeyboardAt(rest) && !hasFocus();
    });
    openKeyboard(rest);
}
