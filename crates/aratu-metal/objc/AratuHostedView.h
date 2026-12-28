#import <UIKit/UIKit.h>

// The view of the app and what it hears, from `src/uikit/view.rs`, and the function of `aratu::main!`.
// The caller owns the view that it returns.
extern void *_Nullable aratu_open_view(void);

typedef NS_ENUM(NSInteger, AratuState) { AratuStateActive, AratuStateInactive, AratuStateHidden };

@protocol AratuHostedView
- (void)aratu_setController:(nonnull UIViewController *)controller;
- (void)aratu_setState:(AratuState)state;
- (void)aratu_give:(nullable NSString *)json;
- (void)aratu_setCanLeave:(BOOL)canLeave;
- (BOOL)aratu_hidesBars;
- (UIStatusBarStyle)aratu_statusBarStyle;
- (BOOL)aratu_takesDragFrom:(CGPoint)start to:(CGPoint)now;
- (void)aratu_lowOnMemory;
- (void)aratu_close;
@end

// What the view tells its controller, from `src/uikit/hosted.rs`.
@protocol AratuAround
- (void)aratu_answer:(nonnull NSString *)json;
- (void)aratu_leave;
@end
