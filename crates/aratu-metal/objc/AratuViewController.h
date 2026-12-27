#import <UIKit/UIKit.h>

NS_ASSUME_NONNULL_BEGIN

/// A screen of an app of Aratu in this one. Push it, present it, or add it as a child, as large as you like.
///
/// The app opens when the controller is first shown, and closes when the controller is released. Under
/// another screen it goes on, without drawing. Several of them can be open at once.
///
/// What it needs is in the Info.plist of this app: `CADisableMinimumFrameDurationOnPhone`, set to true, for
/// 120 frames a second on an iPhone, and the usage descriptions that `aratu build ios --framework` lists.
@interface AratuViewController : UIViewController

- (instancetype)init;

/// Opens the app with a value, which it reads with `given`: a string, a number, a boolean, or an array or a
/// dictionary of these.
- (instancetype)initWithValue:(nullable id)value NS_DESIGNATED_INITIALIZER;
- (nullable instancetype)initWithCoder:(NSCoder *)coder NS_DESIGNATED_INITIALIZER;
- (instancetype)initWithNibName:(nullable NSString *)name bundle:(nullable NSBundle *)bundle NS_UNAVAILABLE;

/// What the app reads with `given`. It follows a new value while it is open.
@property (nonatomic, strong, nullable) id value;

/// Called with what the app tells with `answer`, of the same types as `value`.
@property (nonatomic, copy, nullable) void (^onAnswer)(id _Nullable answer);

/// Called when the first screen of the app is left with its own way back. Without it the controller is
/// popped or dismissed. SwiftUI needs it, as nothing else closes what it shows.
@property (nonatomic, copy, nullable) void (^onClose)(void);

/// Whether the bar of a `UINavigationController` stays over a controller that is pushed there. It is hidden
/// by default, as a `page` of Aratu has a bar of its own.
@property (nonatomic) BOOL showsNavigationBar;

@end

NS_ASSUME_NONNULL_END
