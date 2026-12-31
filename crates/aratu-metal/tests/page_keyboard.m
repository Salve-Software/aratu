// Tests the `browser` example from inside its process: the first keyboard of an app may be that of a page,
// and what the app draws over the page goes with it.
#import "app_test.h"
#import "touches.h"
#import <WebKit/WebKit.h>

static const CGFloat MARGIN = 16;
static NSString *const PLACE_OF_FIELD = @"(() => { const it = document.querySelector('input'); "
                                         "it.scrollIntoView({ block: 'center' }); "
                                         "const box = it.getBoundingClientRect(); "
                                         "return [box.x + box.width / 2, box.y + box.height / 2]; })()";

static void runTests(void) {
    __block CGFloat top = 0;
    __block WKWebView *page;
    __block CGPoint field = CGPointZero;
    waitUntil(@"the page is open", ^BOOL {
        page = (WKWebView *)findView(aratuView(), ^BOOL(UIView *view) {
            return [view isKindOfClass:WKWebView.class];
        });
        return elementLabeled(@"Scroll to the end") != nil;
    });
    dispatch_sync(dispatch_get_main_queue(), ^{
        [NSNotificationCenter.defaultCenter
            addObserverForName:UIKeyboardDidShowNotification
                        object:nil
                         queue:nil
                    usingBlock:^(NSNotification *shown) {
                        top = CGRectGetMinY([shown.userInfo[UIKeyboardFrameEndUserInfoKey] CGRectValue]);
                    }];
        [page evaluateJavaScript:PLACE_OF_FIELD
               completionHandler:^(NSArray<NSNumber *> *place, __unused NSError *error) {
                   CGPoint inPage = CGPointMake(place[0].doubleValue, place[1].doubleValue);
                   field = [page convertPoint:inPage toView:nil];
               }];
    });
    waitUntil(@"the page tells where its field is", ^BOOL {
        return field.y > 0;
    });
    tap(page.window, field);
    waitUntil(@"the first keyboard is up", ^BOOL {
        return top > 0;
    });
    waitUntil(@"the button over the page is over the keyboard", ^BOOL {
        CGFloat bottom = CGRectGetMaxY([elementLabeled(@"Scroll to the end") accessibilityFrame]);
        return fabs(top - bottom - MARGIN) < 1;
    });
}
