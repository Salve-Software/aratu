// Tests the bar and the button of the `gallery` example from inside its process: the views of the
// system behind them have their place and their round corners, and pass the touches on.
#import "app_test.h"
#import <objc/runtime.h>
#import "touches.h"

static BOOL joinsGlass(UIView *view) {
    Class group = NSClassFromString(@"UIGlassContainerEffect");
    return group && [view isKindOfClass:UIVisualEffectView.class] &&
           [((UIVisualEffectView *)view).effect isKindOfClass:group];
}

static UIView *groupAround(UIView *view) {
    while (view && !joinsGlass(view)) {
        view = view.superview;
    }
    return view;
}

static void addMaterials(UIView *root, NSMutableArray<UIVisualEffectView *> *found) {
    if ([root isKindOfClass:UIVisualEffectView.class] && !joinsGlass(root)) {
        [found addObject:(UIVisualEffectView *)root];
        return;
    }
    for (UIView *child in root.subviews) {
        addMaterials(child, found);
    }
}

static UIVisualEffectView *materialIn(CGRect place) {
    NSMutableArray<UIVisualEffectView *> *found = [NSMutableArray array];
    addMaterials(aratuView(), found);
    for (UIVisualEffectView *material in found) {
        CGRect frame = [material convertRect:material.bounds toView:aratuView()];
        if (material.effect && CGRectEqualToRect(CGRectIntegral(frame), place)) {
            return material;
        }
    }
    return nil;
}

static UIVisualEffectView *bar(void) {
    CGRect place = aratuView().bounds;
    place.size.height = aratuView().safeAreaInsets.top + 52;
    return materialIn(place);
}

static UIVisualEffectView *button(void) {
    return materialIn(CGRectIntegral(elementLabeled(@"Back").accessibilityFrame));
}

static CGFloat radiusOf(UIVisualEffectView *material) {
    if (@available(iOS 26.0, *)) {
        if ([material.effect isKindOfClass:UIGlassEffect.class]) {
            return [material effectiveRadiusForCorner:UIRectCornerBottomRight];
        }
    }
    return material.layer.cornerRadius;
}

static int cancelledTouches;

static void countCancelledTouches(void) {
    SEL name = @selector(touchesCancelled:withEvent:);
    Method method = class_getInstanceMethod(aratuView().class, name);
    void (*before)(id, SEL, NSSet *, UIEvent *) = (void *)method_getImplementation(method);
    method_setImplementation(method, imp_implementationWithBlock(^(id view, NSSet *touches, UIEvent *event) {
        cancelledTouches += (int)touches.count;
        before(view, name, touches, event);
    }));
}

static void runTests(void) {
    waitUntil(@"a blur is behind the title", ^BOOL {
        CGRect title = elementLabeled(@"Gallery").accessibilityFrame;
        BOOL isBlurred = [bar().effect isKindOfClass:UIBlurEffect.class];
        return isBlurred && CGRectContainsRect(bar().bounds, title);
    });
    waitUntil(@"a picture opens", ^BOOL {
        return [elementLabeled(@"Picture") accessibilityActivate];
    });
    waitUntil(@"its screen is in place", ^BOOL {
        return CGRectGetMinX(elementLabeled(@"Back").accessibilityFrame) == 16;
    });
    waitUntil(@"a round material is behind the button", ^BOOL {
        return button() && fabs(radiusOf(button()) - 22) < 0.1;
    });
    check(@"it is glass where the system has it", ^BOOL {
        Class glass = NSClassFromString(@"UIGlassEffect");
        return [button().effect isKindOfClass:glass ?: UIBlurEffect.class];
    });
    check(@"it is in one group with the glass of the title", ^BOOL {
        NSMutableArray<UIVisualEffectView *> *found = [NSMutableArray array];
        UIView *group = groupAround(button());
        if (group) {
            addMaterials(group, found);
        }
        return found.count == (NSClassFromString(@"UIGlassContainerEffect") ? 2 : 0);
    });
    waitUntil(@"it is seen over the color of its screen", ^BOOL {
        CGRect place = elementLabeled(@"Back").accessibilityFrame;
        CGFloat middle = CGRectGetMidY(place);
        int glass = brightnessAt(CGPointMake(CGRectGetMinX(place) + 8, middle));
        return glass > brightnessAt(CGPointMake(CGRectGetMinX(place) / 2, middle)) + 10;
    });
    __block CGPoint middle;
    __block UITouch *finger;
    waitUntil(@"a finger is on the glass, and not on what is around it", ^BOOL {
        CGRect place = elementLabeled(@"Back").accessibilityFrame;
        middle = CGPointMake(CGRectGetMidX(place), CGRectGetMidY(place));
        UIView *touched = [aratuView().window hitTest:middle withEvent:nil];
        CGPoint beside = CGPointMake(middle.x, CGRectGetMaxY(place) + 40);
        UIView *other = [aratuView().window hitTest:beside withEvent:nil];
        return [touched isDescendantOfView:button()] && other == aratuView();
    });
    countCancelledTouches();
    check(@"the screen goes while the finger is down", ^BOOL {
        finger = touchDown(aratuView().window, middle);
        return finger.view != aratuView() && [elementLabeled(@"Back") accessibilityActivate];
    });
    waitUntil(@"and the app hears that the finger is gone", ^BOOL {
        return cancelledTouches == 1;
    });
    check(@"which it does not hear twice", ^BOOL {
        sendTouch(finger, middle, UITouchPhaseEnded);
        return cancelledTouches == 1;
    });
    waitUntil(@"the picture opens again", ^BOOL {
        return !elementLabeled(@"Back") && [elementLabeled(@"Picture") accessibilityActivate];
    });
    waitUntil(@"its glass is under a finger", ^BOOL {
        return [[aratuView().window hitTest:middle withEvent:nil] isDescendantOfView:button()];
    });
    tap(aratuView().window, middle);
    waitUntil(@"it goes with its screen", ^BOOL {
        NSMutableArray<UIVisualEffectView *> *found = [NSMutableArray array];
        addMaterials(aratuView(), found);
        return found.count == 1 && bar() && !groupAround(found.firstObject);
    });
}
