#import "AratuNavigation.h"

#import <objc/runtime.h>

@interface AratuNavigation () <UIGestureRecognizerDelegate>
@end

@implementation AratuNavigation {
    __weak UINavigationController *_navigation;
    __weak id<UIGestureRecognizerDelegate> _swipeDelegate;
}

+ (void)hideBarOf:(UINavigationController *)navigation animated:(BOOL)animated {
    if (!navigation.navigationBarHidden) {
        AratuNavigation *change = [AratuNavigation new];
        objc_setAssociatedObject(navigation, self.key, change, OBJC_ASSOCIATION_RETAIN_NONATOMIC);
        [change begin:navigation];
        [navigation setNavigationBarHidden:YES animated:animated];
    }
}

+ (void)showBarOf:(UINavigationController *)navigation animated:(BOOL)animated {
    AratuNavigation *change = objc_getAssociatedObject(navigation, self.key);
    if (change != nil) {
        [change end];
        objc_setAssociatedObject(navigation, self.key, nil, OBJC_ASSOCIATION_RETAIN_NONATOMIC);
        [navigation setNavigationBarHidden:NO animated:animated];
    }
}

+ (const void *)key {
    return (__bridge const void *)self;
}

- (void)begin:(UINavigationController *)navigation {
    _navigation = navigation;
    UIGestureRecognizer *swipe = navigation.interactivePopGestureRecognizer;
    _swipeDelegate = swipe.delegate;
    swipe.delegate = self;
}

- (void)end {
    _navigation.interactivePopGestureRecognizer.delegate = _swipeDelegate;
}

// UIKit's own delegate refuses the swipe as long as the bar is hidden.
- (BOOL)gestureRecognizerShouldBegin:(UIGestureRecognizer *)swipe {
    return _navigation.viewControllers.count > 1 && _navigation.transitionCoordinator == nil;
}

@end
