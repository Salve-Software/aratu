// Tests the `browser` example from inside its process: the position of the web view, who gets the
// touches over it, and what the app draws on top.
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

static CGRect webViewFrame(void) {
    return [webView() convertRect:webView().bounds toView:aratuView()];
}

static CGPoint center(CGRect rect) {
    return CGPointMake(CGRectGetMidX(rect), CGRectGetMidY(rect));
}

static UIView *viewAt(CGPoint point) {
    return [aratuView() hitTest:point withEvent:nil];
}

static int brightnessAt(CGPoint point) {
    CGRect bounds = aratuView().bounds;
    UIGraphicsImageRendererFormat *format = [UIGraphicsImageRendererFormat preferredFormat];
    format.scale = 1;
    UIGraphicsImageRenderer *renderer =
        [[UIGraphicsImageRenderer alloc] initWithBounds:bounds format:format];
    UIImage *image = [renderer imageWithActions:^(__unused UIGraphicsImageRendererContext *context) {
        [aratuView() drawViewHierarchyInRect:bounds afterScreenUpdates:YES];
    }];
    unsigned char pixel[4] = {0};
    CGColorSpaceRef space = CGColorSpaceCreateDeviceRGB();
    CGContextRef context = CGBitmapContextCreate(pixel, 1, 1, 8, 4, space,
                                                 (CGBitmapInfo)kCGImageAlphaPremultipliedLast);
    CGContextTranslateCTM(context, -point.x, point.y - bounds.size.height + 1);
    CGContextDrawImage(context, bounds, image.CGImage);
    CGContextRelease(context);
    CGColorSpaceRelease(space);
    return (pixel[0] + pixel[1] + pixel[2]) / 3;
}

static void testPage(void) {
    waitUntil(@"the page is loaded", ^BOOL {
        return [webView().title isEqualToString:@"The mangrove"] && !webView().isLoading;
    });
    check(@"the web view fills the space below the bar", ^BOOL {
        CGRect bounds = aratuView().bounds;
        CGRect frame = webViewFrame();
        return frame.origin.x == 0 && frame.origin.y > 60 && frame.origin.y < 200
            && frame.size.width == bounds.size.width
            && CGRectGetMaxY(frame) == bounds.size.height;
    });
    check(@"the page gets the touches on it", ^BOOL {
        UIView *hit = viewAt(center(webViewFrame()));
        return hit != nil && [hit isDescendantOfView:webView()];
    });
    check(@"the app gets the touches on the bar", ^BOOL {
        CGPoint onBar = CGPointMake(center(webViewFrame()).x, webViewFrame().origin.y - 20);
        return viewAt(onBar) == aratuView();
    });
    check(@"VoiceOver finds the bar and the page", ^BOOL {
        for (id element in aratuView().accessibilityElements) {
            if ([element isKindOfClass:UIView.class] && [webView() isDescendantOfView:element]) {
                return elementLabeled(@"Back") != nil;
            }
        }
        return NO;
    });
}

static void testSheet(void) {
    __block int brightness = 0;
    __block CGPoint margin;
    waitUntil(@"the page is drawn", ^BOOL {
        margin = CGPointMake(6, webViewFrame().origin.y + 300);
        brightness = brightnessAt(margin);
        return brightness > 240;
    });
    check(@"the sheet opens", ^BOOL { return [elementLabeled(@"More") accessibilityActivate]; });
    waitUntil(@"the sheet shows the result of a script", ^BOOL {
        for (id element in aratuView().accessibilityElements) {
            NSString *label = [element accessibilityLabel];
            if ([label hasSuffix:@" words"] && label.integerValue > 100) {
                return YES;
            }
        }
        return NO;
    });
    waitUntil(@"the page is dimmed", ^BOOL {
        int dimmed = brightnessAt(margin);
        return dimmed > 100 && dimmed < brightness - 60;
    });
    check(@"the sheet gets the touches over the page", ^BOOL {
        return viewAt(center(webViewFrame())) == aratuView();
    });
    check(@"the sheet closes", ^BOOL { return [elementLabeled(@"Done") accessibilityActivate]; });
    waitUntil(@"the page is as it was", ^BOOL {
        UIView *hit = viewAt(center(webViewFrame()));
        return [hit isDescendantOfView:webView()] && brightnessAt(margin) == brightness;
    });
}

static UIAlertController *shownDialog(void) {
    UIViewController *shown = aratuView().window.rootViewController.presentedViewController;
    BOOL isDialog = [shown isKindOfClass:UIAlertController.class] && !shown.isBeingPresented
        && !shown.isBeingDismissed;
    return isDialog ? (UIAlertController *)shown : nil;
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

static void tapButton(NSString *title) {
    __block UIWindow *window;
    __block CGPoint point;
    dispatch_sync(dispatch_get_main_queue(), ^{
        UIView *label = findView(shownDialog().view, ^BOOL(UIView *view) {
            return [view isKindOfClass:UILabel.class] && [((UILabel *)view).text isEqual:title];
        });
        window = label.window;
        point = center([label convertRect:label.bounds toView:nil]);
    });
    tap(window, point);
}

static void answerDialog(NSString *script, NSString *text, NSString *button, NSString *expected) {
    resultOf([NSString stringWithFormat:@"setTimeout(() => { answer = %@ }); 0", script]);
    waitUntil([script stringByAppendingString:@" shows a dialog"], ^BOOL {
        return shownDialog() != nil;
    });
    dispatch_sync(dispatch_get_main_queue(), ^{
        shownDialog().textFields.firstObject.text = text;
    });
    tapButton(button);
    waitUntil([button stringByAppendingString:@" closes it"], ^BOOL {
        return aratuView().window.rootViewController.presentedViewController == nil;
    });
    NSString *answer = resultOf(@"String(answer)");
    check([@"the script gets " stringByAppendingString:expected], ^BOOL {
        return [answer isEqualToString:expected];
    });
}

static void testDialogs(void) {
    resultOf(@"var answer; 0");
    answerDialog(@"alert('Tide')", nil, @"OK", @"undefined");
    answerDialog(@"confirm('Leave?')", nil, @"OK", @"true");
    answerDialog(@"confirm('Leave?')", nil, @"Cancel", @"false");
    answerDialog(@"prompt('Name?', 'Crab')", @"Heron", @"OK", @"Heron");
    answerDialog(@"prompt('Name?', 'Crab')", nil, @"Cancel", @"null");
}

static UITextField *editorOfApp(void) {
    return (UITextField *)findView(aratuView(), ^BOOL(UIView *view) {
        return [NSStringFromClass(view.class) isEqualToString:@"AratuEditor"];
    });
}

static void tapAddress(void) {
    __block CGPoint point;
    __block UIWindow *window;
    dispatch_sync(dispatch_get_main_queue(), ^{
        point = center([elementLabeled(@"Search the web by address") accessibilityFrame]);
        window = aratuView().window;
    });
    tap(window, point);
    waitUntil(@"the address has the keyboard", ^BOOL { return editorOfApp().isFirstResponder; });
}

static void tapFieldOfPage(void) {
    NSString *place = resultOf(@"let box = document.querySelector('input').getBoundingClientRect();"
                                "`{${box.x + 20}, ${box.y + 20}}`");
    __block CGPoint point = CGPointFromString(place);
    __block UIWindow *window;
    dispatch_sync(dispatch_get_main_queue(), ^{
        point = [webView() convertPoint:point toView:nil];
        window = aratuView().window;
    });
    tap(window, point);
}

static void testFocus(void) {
    tapAddress();
    tapFieldOfPage();
    waitUntil(@"a field of the page takes the keyboard from it", ^BOOL {
        return !editorOfApp().isFirstResponder && editorOfApp().text.length == 0;
    });
    NSString *focused = resultOf(@"document.hasFocus() && document.activeElement.tagName");
    check(@"and writes in the page", ^BOOL { return [focused isEqualToString:@"INPUT"]; });

    tapAddress();
    resultOf(@"setTimeout(() => alert('Tide')); 0");
    waitUntil(@"a dialog is over the address", ^BOOL { return shownDialog() != nil; });
    tapButton(@"OK");
    waitUntil(@"the address has the keyboard again", ^BOOL {
        return editorOfApp().isFirstResponder;
    });
}

static void testNewWindow(void) {
    resultOf(@"let link = document.createElement('a'); link.target = '_blank';"
             "link.href = 'data:text/html,<title>Another page</title>'; link.click(); 0");
    waitUntil(@"a link to a new window opens in the page", ^BOOL {
        return [webView().title isEqualToString:@"Another page"];
    });
}

static void testLostProcess(void) {
    dispatch_sync(dispatch_get_main_queue(), ^{
        [webView() _killWebContentProcess];
    });
    waitUntil(@"a page whose process ended is loaded again", ^BOOL {
        return [webView().title isEqualToString:@"The mangrove"] && !webView().isLoading;
    });
}

static void activate(NSString *label) {
    dispatch_sync(dispatch_get_main_queue(), ^{
        [elementLabeled(label) accessibilityActivate];
    });
}

static void testScroll(void) {
    NSString *wayUp = @"Scroll to the top";
    check(@"at the top there is no way up", ^BOOL { return elementLabeled(wayUp) == nil; });
    waitUntil(@"the app follows how far the page is scrolled", ^BOOL {
        webView().scrollView.contentOffset = CGPointMake(0, 500);
        return elementLabeled(wayUp) != nil;
    });
    activate(wayUp);
    waitUntil(@"the way up leads there and goes", ^BOOL {
        return webView().scrollView.contentOffset.y < 1 && elementLabeled(wayUp) == nil;
    });
}

static void testFailure(void) {
    NSString *failure = @"This page did not load";
    NSString *refused = @"Could not connect to the server.";
    resultOf(@"location.href = 'https://127.0.0.1:49151/'; 0");
    waitUntil(@"the app tells why a page did not load", ^BOOL {
        return elementLabeled(failure) != nil && elementLabeled(refused) != nil;
    });
    activate(@"Try again");
    waitUntil(@"and tells it again after another attempt", ^BOOL {
        return !webView().isLoading && elementLabeled(refused) != nil;
    });
    dispatch_sync(dispatch_get_main_queue(), ^{ [webView() reload]; });
    waitUntil(@"until something else loads", ^BOOL { return elementLabeled(failure) == nil; });
}

static void runTests(void) {
    testPage();
    testSheet();
    testScroll();
    testDialogs();
    testFocus();
    testNewWindow();
    testLostProcess();
    testFailure();
}
