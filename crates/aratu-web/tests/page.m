// Looks at the `browser` example from inside its own process: where UIKit has the page, who gets the
// touches on it, and what of the app's own is over it.
#import <UIKit/UIKit.h>
#import <WebKit/WebKit.h>

static UIView *find(UIView *view, BOOL (^wanted)(UIView *)) {
    if (wanted(view)) {
        return view;
    }
    for (UIView *inside in view.subviews) {
        UIView *found = find(inside, wanted);
        if (found) {
            return found;
        }
    }
    return nil;
}

static UIView *surface(void) {
    for (UIScene *scene in UIApplication.sharedApplication.connectedScenes) {
        for (UIWindow *window in ((UIWindowScene *)scene).windows) {
            UIView *found = find(window, ^BOOL(UIView *view) {
                return [NSStringFromClass(view.class) isEqualToString:@"AratuView"];
            });
            if (found) {
                return found;
            }
        }
    }
    return nil;
}

static WKWebView *page(void) {
    return (WKWebView *)find(surface(), ^BOOL(UIView *view) {
        return [view isKindOfClass:WKWebView.class];
    });
}

static CGRect place(void) {
    return [page() convertRect:page().bounds toView:surface()];
}

static CGPoint middle(CGRect rect) {
    return CGPointMake(CGRectGetMidX(rect), CGRectGetMidY(rect));
}

static id named(NSString *label) {
    for (id element in surface().accessibilityElements) {
        if (![element isKindOfClass:UIView.class]
            && [[element accessibilityLabel] isEqualToString:label]) {
            return element;
        }
    }
    return nil;
}

// How light the screen is at a point, from 0 to 255.
static int light(CGPoint point) {
    UIGraphicsImageRendererFormat *format = [UIGraphicsImageRendererFormat preferredFormat];
    format.scale = 1;
    UIGraphicsImageRenderer *renderer =
        [[UIGraphicsImageRenderer alloc] initWithBounds:surface().bounds format:format];
    UIImage *image = [renderer imageWithActions:^(__unused UIGraphicsImageRendererContext *context) {
        [surface() drawViewHierarchyInRect:surface().bounds afterScreenUpdates:YES];
    }];
    unsigned char pixel[4] = {0};
    CGColorSpaceRef space = CGColorSpaceCreateDeviceRGB();
    CGContextRef one = CGBitmapContextCreate(pixel, 1, 1, 8, 4, space,
                                             (CGBitmapInfo)kCGImageAlphaPremultipliedLast);
    CGContextTranslateCTM(one, -point.x, point.y - surface().bounds.size.height + 1);
    CGContextDrawImage(one, surface().bounds, image.CGImage);
    CGContextRelease(one);
    CGColorSpaceRelease(space);
    return (pixel[0] + pixel[1] + pixel[2]) / 3;
}

static void fail(NSString *what) {
    printf("FAILED: %s\nThe page is at %s of %s. On the screen:\n", what.UTF8String,
           NSStringFromCGRect(place()).UTF8String,
           NSStringFromCGRect(surface().bounds).UTF8String);
    for (id element in surface().accessibilityElements) {
        printf("  %s '%s'\n", NSStringFromClass([element class]).UTF8String,
               [element accessibilityLabel].UTF8String);
    }
    exit(1);
}

static void check(NSString *what, BOOL (^holds)(void)) {
    dispatch_sync(dispatch_get_main_queue(), ^{
        if (!holds()) {
            fail([@"not so: " stringByAppendingString:what]);
        }
        printf("  %s\n", what.UTF8String);
    });
}

static void await(NSString *what, BOOL (^look)(void)) {
    __block BOOL found = NO;
    for (int tries = 0; tries < 160 && !found; tries++) {
        usleep(50000);
        dispatch_sync(dispatch_get_main_queue(), ^{
            found = look();
        });
    }
    dispatch_sync(dispatch_get_main_queue(), ^{
        if (!found) {
            fail([@"no sign of " stringByAppendingString:what]);
        }
        printf("  %s\n", what.UTF8String);
    });
}

static void use(void) {
    await(@"the page, which came", ^BOOL {
        return [page().title isEqualToString:@"The mangrove"] && !page().isLoading;
    });
    check(@"it has all the room under the bar", ^BOOL {
        CGRect bounds = surface().bounds;
        CGRect at = place();
        return at.origin.x == 0 && at.origin.y > 60 && at.origin.y < 200
            && at.size.width == bounds.size.width && CGRectGetMaxY(at) == bounds.size.height;
    });
    check(@"a touch on it is its own", ^BOOL {
        UIView *hit = [surface() hitTest:middle(place()) withEvent:nil];
        return hit != nil && [hit isDescendantOfView:page()];
    });
    check(@"one on the bar is the app's", ^BOOL {
        CGPoint above = CGPointMake(middle(place()).x, place().origin.y - 20);
        return [surface() hitTest:above withEvent:nil] == surface();
    });
    check(@"a reader goes from the bar to what is in the page", ^BOOL {
        for (id element in surface().accessibilityElements) {
            if ([element isKindOfClass:UIView.class] && [page() isDescendantOfView:element]) {
                return named(@"Back") != nil;
            }
        }
        return NO;
    });
    __block int before = 0;
    __block CGPoint margin;
    await(@"the page, drawn", ^BOOL {
        margin = CGPointMake(6, place().origin.y + 300);
        before = light(margin);
        return before > 240;
    });

    check(@"the sheet is asked for", ^BOOL { return [named(@"More") accessibilityActivate]; });
    await(@"what a script says of the page", ^BOOL {
        for (id element in surface().accessibilityElements) {
            NSString *label = [element accessibilityLabel];
            if ([label hasSuffix:@" words"] && label.integerValue > 100) {
                return YES;
            }
        }
        return NO;
    });
    await(@"the sheet's shade over the page", ^BOOL {
        int now = light(margin);
        return now > 100 && now < before - 60;
    });
    check(@"which takes the touches there", ^BOOL {
        return [surface() hitTest:middle(place()) withEvent:nil] == surface();
    });
    check(@"the sheet is put away", ^BOOL { return [named(@"Done") accessibilityActivate]; });
    await(@"the page as it was", ^BOOL {
        UIView *hit = [surface() hitTest:middle(place()) withEvent:nil];
        return [hit isDescendantOfView:page()] && light(margin) == before;
    });
    printf("ok\n");
    exit(0);
}

__attribute__((constructor)) static void begin(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_DEFAULT, 0), ^{ use(); });
}
