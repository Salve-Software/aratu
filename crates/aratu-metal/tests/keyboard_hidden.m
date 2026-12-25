// Tests the `chat` example from inside its process: the keyboard gives its place to a bar of emoji,
// and the field goes on being edited.
#import "app_test.h"
#import "touches.h"

static const CGFloat PADDING = 8;
static const int PART_OF_SLIDE = 120000;
static const int SLIDE = 700000;

static CGFloat keyboardTop(void) {
    [aratuView() layoutIfNeeded];
    return CGRectGetMinY(aratuView().keyboardLayoutGuide.layoutFrame);
}

static BOOL isFieldOver(CGFloat top) {
    CGFloat bottom = CGRectGetMaxY([elementLabeled(@"Message") accessibilityFrame]);
    return fabs(top - bottom - PADDING) < 1;
}

static BOOL isWritten(NSString *text) {
    return [[elementLabeled(@"Message") accessibilityValue] isEqualToString:text];
}

static void tapElement(NSString *label) {
    __block CGRect frame;
    __block UIWindow *window;
    dispatch_sync(dispatch_get_main_queue(), ^{
        window = aratuView().window;
        frame = [elementLabeled(label) accessibilityFrame];
    });
    tap(window, CGPointMake(CGRectGetMidX(frame), CGRectGetMidY(frame)));
}

static UIView<UIKeyInput> *editor(void) {
    return (UIView<UIKeyInput> *)findView(aratuView(), ^BOOL(UIView *view) {
        return view.isFirstResponder && [view conformsToProtocol:@protocol(UIKeyInput)];
    });
}

static void type(NSString *letter, NSString *written) {
    waitUntil(@"the field goes on being edited", ^BOOL {
        return editor() != nil;
    });
    dispatch_sync(dispatch_get_main_queue(), ^{
        [editor() insertText:letter];
    });
    waitUntil(@"what is typed gets to it", ^BOOL {
        return isWritten(written);
    });
}

static void waitForKeyboard(NSString *what, BOOL isUp, CGFloat rest) {
    waitUntil(what, ^BOOL {
        CGFloat top = keyboardTop();
        return isUp ? top < rest - 200 && isFieldOver(top) : fabs(top - rest) < 1 && isFieldOver(rest);
    });
}

static void runTests(void) {
    __block CGFloat rest;
    waitUntil(@"the chat is open", ^BOOL {
        rest = keyboardTop();
        return elementLabeled(@"Emoji") != nil;
    });
    tapElement(@"Message");
    waitForKeyboard(@"the keyboard is up, under the field", YES, rest);

    tapElement(@"Emoji");
    waitForKeyboard(@"the keyboard leaves, and the field goes down with it", NO, rest);
    type(@"a", @"a");
    check(@"with no keyboard", ^BOOL {
        return fabs(keyboardTop() - rest) < 1;
    });

    tapElement(@"Message");
    waitForKeyboard(@"a touch in the field shows the keyboard", YES, rest);
    tapElement(@"Keyboard");
    tapElement(@"Emoji");
    waitForKeyboard(@"it leaves again", NO, rest);
    tapElement(@"Keyboard");
    waitForKeyboard(@"and the app shows it", YES, rest);

    tapElement(@"Emoji");
    usleep(PART_OF_SLIDE);
    tapElement(@"Keyboard");
    usleep(SLIDE);
    waitForKeyboard(@"shown again on its way down, it stays", YES, rest);
    type(@"b", @"ab");
}
