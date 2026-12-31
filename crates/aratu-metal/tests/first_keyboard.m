// Tests the `chat` example from inside its process: the first keyboard of an app takes the screen along. The
// test does not ask for the guide of the keyboard, whose first use is what has to come in time.
#import "app_test.h"
#import "touches.h"

static const CGFloat PADDING = 6;

static void runTests(void) {
    __block CGFloat top = 0;
    __block CGRect field;
    __block UIWindow *window;
    waitUntil(@"the chat is open", ^BOOL {
        window = aratuView().window;
        field = [elementLabeled(@"Message") accessibilityFrame];
        return elementLabeled(@"Emoji") != nil;
    });
    dispatch_sync(dispatch_get_main_queue(), ^{
        [NSNotificationCenter.defaultCenter
            addObserverForName:UIKeyboardDidShowNotification
                        object:nil
                         queue:nil
                    usingBlock:^(NSNotification *shown) {
                        top = CGRectGetMinY([shown.userInfo[UIKeyboardFrameEndUserInfoKey] CGRectValue]);
                    }];
    });
    tap(window, CGPointMake(CGRectGetMidX(field), CGRectGetMidY(field)));
    waitUntil(@"the first keyboard is up", ^BOOL {
        return top > 0;
    });
    check(@"the field is right over it", ^BOOL {
        CGFloat bottom = CGRectGetMaxY([elementLabeled(@"Message") accessibilityFrame]);
        printf("  the keyboard begins at %.1f, the field ends at %.1f\n", top, bottom);
        return fabs(top - bottom - PADDING) < 1;
    });
}
