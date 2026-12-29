// Tests the `components` example from inside its process: UIKit takes the fields for a user name and a
// password together, fills in both and offers to save them as their page leaves. No keychain is read or
// written: what is filled in comes from the test, and nobody answers the offer.
#import "app_test.h"
#import "touches.h"
#import <objc/message.h>

static NSString *const EMAIL = @"ana@example.com";
static NSString *const PASSWORD = @"tide-Harbor-29";
static NSString *const OFFER = @"PasswordSaving";
static const int SETTLING = 700000;

@interface UIKeyboardImpl : UIView
+ (instancetype)activeInstance;
- (NSDictionary *)_autofillGroup;
- (id)keyboardStateManager;
@end

static UIView *focused(void) {
    return findView(aratuView(), ^BOOL(UIView *view) {
        return view.isFirstResponder;
    });
}

static UIKeyboardImpl *keyboard(void) {
    return [NSClassFromString(@"UIKeyboardImpl") activeInstance];
}

// As a tap on what the keyboard offers does.
static void fillIn(NSDictionary *contents) {
    Class suggestions = NSClassFromString(@"UIAutoFillTextSuggestion");
    SEL make = NSSelectorFromString(@"autoFillSuggestionWithContents:");
    SEL insert = NSSelectorFromString(@"insertAutoFillTextSuggestion:");
    id suggestion = ((id (*)(id, SEL, id))objc_msgSend)(suggestions, make, contents);
    ((BOOL (*)(id, SEL, id))objc_msgSend)([keyboard() keyboardStateManager], insert, suggestion);
}

static BOOL isShown(NSString *controller) {
    for (UIScene *scene in UIApplication.sharedApplication.connectedScenes) {
        for (UIWindow *window in ((UIWindowScene *)scene).windows) {
            UIViewController *shown = window.rootViewController;
            for (; shown; shown = shown.presentedViewController) {
                if ([NSStringFromClass(shown.class) containsString:controller]) {
                    return YES;
                }
            }
        }
    }
    return NO;
}

static UIWindow *window(void) {
    __block UIWindow *window;
    dispatch_sync(dispatch_get_main_queue(), ^{
        window = aratuView().window;
    });
    return window;
}

static void tapOn(NSString *label) {
    __block CGRect frame;
    dispatch_sync(dispatch_get_main_queue(), ^{
        frame = [elementLabeled(label) accessibilityFrame];
    });
    tap(window(), CGPointMake(CGRectGetMinX(frame) + 40, CGRectGetMidY(frame)));
    usleep(SETTLING);
}

static BOOL openPage(NSString *name) {
    UIAccessibilityElement *row = elementLabeled(name);
    if (row && CGRectContainsRect(aratuView().bounds, row.accessibilityFrame)) {
        return [row accessibilityActivate];
    }
    [elementLabeled(@"Actions") ?: row accessibilityScroll:UIAccessibilityScrollDirectionDown];
    return NO;
}

static NSString *valueOf(NSString *label) {
    return [elementLabeled(label) accessibilityValue];
}

static void runTests(void) {
    waitUntil(@"the page with the fields opens", ^BOOL { return openPage(@"Text field"); });
    usleep(SETTLING);
    tapOn(@"Password");
    waitUntil(@"UIKit takes both fields together", ^BOOL {
        NSDictionary *group = [keyboard() _autofillGroup];
        UITextField *name = group[UITextContentTypeUsername];
        UITextField *password = group[UITextContentTypePassword];
        return name && password.isFirstResponder && password.isSecureTextEntry;
    });
    check(@"nothing of the fields of UIKit is seen", ^BOOL {
        UIView *holder = [keyboard()._autofillGroup[UITextContentTypePassword] superview];
        return holder.clipsToBounds && CGRectIsEmpty(holder.bounds);
    });
    dispatch_sync(dispatch_get_main_queue(), ^{
        fillIn(@{UITextContentTypeUsername : EMAIL, UITextContentTypePassword : PASSWORD});
    });
    waitUntil(@"what UIKit fills in gets to both fields of the app", ^BOOL {
        return [valueOf(@"Email") isEqualToString:EMAIL]
            && valueOf(@"Password").length == PASSWORD.length;
    });
    usleep(SETTLING);
    dispatch_sync(dispatch_get_main_queue(), ^{
        [(id<UIKeyInput>)focused() insertText:@"0"];
    });
    waitUntil(@"who goes on typing does so where UIKit ended", ^BOOL {
        return valueOf(@"Password").length == PASSWORD.length + 1
            && [valueOf(@"Email") isEqualToString:EMAIL];
    });
    check(@"nothing is offered to save while the page is there", ^BOOL { return !isShown(OFFER); });
    tapOn(@"Email");
    usleep(SETTLING);
    check(@"nor as another field is written in", ^BOOL { return !isShown(OFFER); });
    dispatch_sync(dispatch_get_main_queue(), ^{ [elementLabeled(@"Back") accessibilityActivate]; });
    waitUntil(@"it is as the page leaves", ^BOOL { return isShown(OFFER); });
    check(@"the page has left", ^BOOL { return elementLabeled(@"Password") == nil; });
}
