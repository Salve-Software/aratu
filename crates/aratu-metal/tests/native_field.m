// Tests the `views` example from inside its process: a field of UIKit that is low on the page comes over the
// keyboard, as one of the app does.
#import "app_test.h"
#import "touches.h"

static const CGFloat MARGIN = 8;
static const CGFloat STEP = 60;
static const CGFloat BESIDE_THE_CARDS = 8;
static const int STILL = 12;

static UITextField *nameOfRoom(void) {
    return (UITextField *)findView(aratuView(), ^BOOL(UIView *view) {
        return [view isKindOfClass:UITextField.class] &&
               [((UITextField *)view).placeholder isEqualToString:@"Name of the room"];
    });
}

static CGRect placeOnMain(void) {
    __block CGRect place;
    dispatch_sync(dispatch_get_main_queue(), ^{
        UITextField *field = nameOfRoom();
        place = [field convertRect:field.bounds toView:nil];
    });
    return place;
}

static void runTests(void) {
    __block CGFloat top = 0;
    __block UIWindow *window;
    waitUntil(@"the page is open", ^BOOL {
        window = aratuView().window;
        return nameOfRoom() != nil && elementLabeled(@"Views") != nil;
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
    CGFloat height = CGRectGetHeight(window.bounds);
    while (CGRectGetMaxY(placeOnMain()) > height - STEP) {
        CGPoint from = CGPointMake(BESIDE_THE_CARDS, height / 2);
        drag(window, from, CGPointMake(from.x, from.y - STEP), STILL);
        usleep(200000);
    }
    CGRect before = placeOnMain();
    tap(window, CGPointMake(CGRectGetMidX(before), CGRectGetMidY(before)));
    waitUntil(@"the keyboard is up", ^BOOL {
        return top > 0;
    });
    check(@"it covers where the field was", ^BOOL {
        return CGRectGetMaxY(before) > top;
    });
    waitUntil(@"the field is over it", ^BOOL {
        UITextField *field = nameOfRoom();
        CGFloat bottom = CGRectGetMaxY([field convertRect:field.bounds toView:nil]);
        return field.isFirstResponder && fabs(top - bottom - MARGIN) < 1;
    });
}
