// What the tests of the `browser` example share: its web view, its field, and scripts in its page.
#import <WebKit/WebKit.h>

#import "../../aratu-metal/tests/app_test.h"
#import "../../aratu-metal/tests/touches.h"

@interface WKWebView (Testing)
- (void)_killWebContentProcess;
@end

static WKWebView *webView(void) {
    return (WKWebView *)findView(aratuView(), ^BOOL(UIView *view) {
        return [view isKindOfClass:WKWebView.class];
    });
}

static CGPoint center(CGRect rect) {
    return CGPointMake(CGRectGetMidX(rect), CGRectGetMidY(rect));
}

static NSString *resultOf(NSString *script) {
    __block NSString *result;
    dispatch_semaphore_t isDone = dispatch_semaphore_create(0);
    dispatch_async(dispatch_get_main_queue(), ^{
        [webView() evaluateJavaScript:script completionHandler:^(id value, __unused NSError *error) {
            result = [value description];
            dispatch_semaphore_signal(isDone);
        }];
    });
    dispatch_semaphore_wait(isDone, dispatch_time(DISPATCH_TIME_NOW, 5 * NSEC_PER_SEC));
    return result;
}

static void waitForResult(NSString *script, NSString *expected) {
    NSString *result;
    for (int attempt = 0; attempt < 100 && ![result isEqualToString:expected]; attempt++) {
        usleep(50000);
        result = resultOf(script);
    }
    BOOL isSo = [result isEqualToString:expected];
    NSString *what = [NSString stringWithFormat:@"%@ is %@", script, expected];
    check(isSo ? what : [what stringByAppendingFormat:@", and not %@", result], ^BOOL { return isSo; });
}

static UITextField *editorOfApp(void) {
    return (UITextField *)findView(aratuView(), ^BOOL(UIView *view) {
        return [NSStringFromClass(view.class) isEqualToString:@"AratuEditor"];
    });
}

__attribute__((unused)) static void tapAddress(void) {
    __block CGPoint point;
    __block UIWindow *window;
    dispatch_sync(dispatch_get_main_queue(), ^{
        point = center([elementLabeled(@"Search the web by address") accessibilityFrame]);
        window = aratuView().window;
    });
    tap(window, point);
    waitUntil(@"the address has the keyboard", ^BOOL { return editorOfApp().isFirstResponder; });
}

static void activate(NSString *label) {
    dispatch_sync(dispatch_get_main_queue(), ^{
        [elementLabeled(label) accessibilityActivate];
    });
}
