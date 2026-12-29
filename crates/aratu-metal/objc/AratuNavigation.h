#import <UIKit/UIKit.h>

// Hides the bar of a navigation controller while a screen of Aratu is on top of it, and has the swipe back
// go on without the bar. A bar that the app hid itself is left as it is.
@interface AratuNavigation : NSObject
+ (void)hideBarOf:(nonnull UINavigationController *)navigation animated:(BOOL)animated;
+ (void)showBarOf:(nonnull UINavigationController *)navigation animated:(BOOL)animated;
@end
