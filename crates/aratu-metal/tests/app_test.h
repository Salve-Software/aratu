// Helpers for tests that run inside the process of an app, loaded into it as a library.
#import <UIKit/UIKit.h>

static UIView *findView(UIView *root, BOOL (^matches)(UIView *)) {
    if (matches(root)) {
        return root;
    }
    for (UIView *child in root.subviews) {
        UIView *found = findView(child, matches);
        if (found) {
            return found;
        }
    }
    return nil;
}

static UIView *aratuView(void) {
    for (UIScene *scene in UIApplication.sharedApplication.connectedScenes) {
        for (UIWindow *window in ((UIWindowScene *)scene).windows) {
            UIView *found = findView(window, ^BOOL(UIView *view) {
                return [NSStringFromClass(view.class) isEqualToString:@"AratuView"];
            });
            if (found) {
                return found;
            }
        }
    }
    return nil;
}

static BOOL holdsOthers(NSObject *element) {
    return [NSStringFromClass(element.class) isEqualToString:@"AratuScroller"]
        || (element.accessibilityTraits & UIAccessibilityTraitTabBar);
}

// In reading order, with the elements of a list or a bar of tabs in its place.
static NSArray *elementsIn(NSObject *container) {
    NSMutableArray *found = [NSMutableArray array];
    for (id element in container.accessibilityElements) {
        if (holdsOthers(element)) {
            [found addObjectsFromArray:elementsIn(element)];
        } else {
            [found addObject:element];
        }
    }
    return found;
}

__unused static UIAccessibilityElement *elementLabeled(NSString *label) {
    for (id element in elementsIn(aratuView())) {
        if ([element isKindOfClass:UIAccessibilityElement.class]
            && [[element accessibilityLabel] isEqualToString:label]) {
            return element;
        }
    }
    return nil;
}

// The mean of the colors of a pixel on the screen, from 0 to 255.
__unused static int brightnessAt(CGPoint point) {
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

static void fail(NSString *message) {
    printf("FAILED: %s\nAccessibility elements:\n", message.UTF8String);
    for (id element in elementsIn(aratuView())) {
        CGRect frame = [element accessibilityFrame];
        printf("  %s '%s' '%s' %s\n", NSStringFromClass([element class]).UTF8String,
               [element accessibilityLabel].UTF8String, [element accessibilityValue].UTF8String,
               NSStringFromCGRect(frame).UTF8String);
    }
    exit(1);
}

__unused static void check(NSString *what, BOOL (^condition)(void)) {
    dispatch_sync(dispatch_get_main_queue(), ^{
        if (!condition()) {
            fail([@"expected that " stringByAppendingString:what]);
        }
        printf("  %s\n", what.UTF8String);
    });
}

static void waitUntil(NSString *what, BOOL (^condition)(void)) {
    __block BOOL holds = NO;
    for (int attempt = 0; attempt < 160 && !holds; attempt++) {
        usleep(50000);
        dispatch_sync(dispatch_get_main_queue(), ^{
            holds = condition();
        });
    }
    dispatch_sync(dispatch_get_main_queue(), ^{
        if (!holds) {
            fail([@"timed out waiting until " stringByAppendingString:what]);
        }
        printf("  %s\n", what.UTF8String);
    });
}

static void runTests(void);

__attribute__((constructor)) static void start(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_DEFAULT, 0), ^{
        runTests();
        printf("ok\n");
        exit(0);
    });
}
