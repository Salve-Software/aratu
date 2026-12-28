#import "AratuViewController.h"

#import "AratuDragGate.h"
#import "AratuHostedView.h"
#import "AratuNavigation.h"

typedef NS_ENUM(NSInteger, Appearance) { AppearanceGone, AppearanceMoving, AppearanceShown };

static NSString *JSONOf(id value) {
    if (![NSJSONSerialization isValidJSONObject:@[ value ]]) {
        [NSException raise:NSInvalidArgumentException
                    format:@"The value of an AratuViewController is a string, a number, a boolean, or an "
                           @"array or a dictionary of these, and %@ is not.",
                           value];
    }
    NSData *data = [NSJSONSerialization dataWithJSONObject:value options:NSJSONWritingFragmentsAllowed error:nil];
    return [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding];
}

static id ValueOf(NSString *json) {
    NSData *data = [json dataUsingEncoding:NSUTF8StringEncoding];
    id value = [NSJSONSerialization JSONObjectWithData:data options:NSJSONReadingFragmentsAllowed error:nil];
    return value == NSNull.null ? nil : value;
}

@interface AratuViewController () <AratuAround>
@end

@implementation AratuViewController {
    UIView<AratuHostedView> *_app;
    __weak UINavigationController *_navigation;
    Appearance _appearance;
    UISceneActivationState _sceneState;
}

- (instancetype)init {
    return [self initWithValue:nil];
}

- (instancetype)initWithValue:(id)value {
    if ((self = [super initWithNibName:nil bundle:nil])) {
        self.value = value;
        [self followScenes];
    }
    return self;
}

- (instancetype)initWithCoder:(NSCoder *)coder {
    if ((self = [super initWithCoder:coder])) {
        [self followScenes];
    }
    return self;
}

- (void)dealloc {
    UIView<AratuHostedView> *app = _app;
    if (NSThread.isMainThread) {
        [app aratu_close];
    } else {
        dispatch_async(dispatch_get_main_queue(), ^{
            [app aratu_close];
        });
    }
}

- (void)setValue:(id)value {
    NSString *json = value == nil ? nil : JSONOf(value);
    _value = value;
    [_app aratu_give:json];
}

- (void)setOnClose:(void (^)(void))onClose {
    _onClose = [onClose copy];
    [self tellWhetherItCanLeave];
}

- (void)setShowsNavigationBar:(BOOL)showsNavigationBar {
    _showsNavigationBar = showsNavigationBar;
    if (_appearance != AppearanceGone) {
        [self showOrHideNavigationBar:NO];
    }
}

#pragma mark - What UIKit calls

- (void)loadView {
    _app = (__bridge_transfer UIView<AratuHostedView> *)aratu_open_view();
    [_app aratu_setController:self];
    [_app aratu_give:self.value == nil ? nil : JSONOf(self.value)];
    [_app addGestureRecognizer:[AratuDragGate new]];
    self.view = _app;
}

- (void)viewWillAppear:(BOOL)animated {
    [super viewWillAppear:animated];
    _navigation = [self navigationAround];
    [self showOrHideNavigationBar:animated];
    [self tellWhetherItCanLeave];
    [self becomes:AppearanceMoving];
}

- (void)viewDidAppear:(BOOL)animated {
    [super viewDidAppear:animated];
    UIWindowScene *scene = _app.window.windowScene;
    _sceneState = scene == nil ? UISceneActivationStateForegroundActive : scene.activationState;
    [self becomes:AppearanceShown];
}

- (void)viewWillDisappear:(BOOL)animated {
    [super viewWillDisappear:animated];
    [self giveNavigationBarBack:animated];
    [self becomes:AppearanceMoving];
}

- (void)viewDidDisappear:(BOOL)animated {
    [super viewDidDisappear:animated];
    [self becomes:AppearanceGone];
}

- (void)didMoveToParentViewController:(UIViewController *)parent {
    [super didMoveToParentViewController:parent];
    [self tellWhetherItCanLeave];
}

- (void)didReceiveMemoryWarning {
    [super didReceiveMemoryWarning];
    [_app aratu_lowOnMemory];
}

- (BOOL)prefersStatusBarHidden {
    return [_app aratu_hidesBars] || super.prefersStatusBarHidden;
}

- (BOOL)prefersHomeIndicatorAutoHidden {
    return [_app aratu_hidesBars];
}

- (UIStatusBarAnimation)preferredStatusBarUpdateAnimation {
    return UIStatusBarAnimationFade;
}

- (UIStatusBarStyle)preferredStatusBarStyle {
    UIStatusBarStyle seen = [_app aratu_statusBarStyle];
    if (seen != UIStatusBarStyleDefault) {
        return seen;
    }
    switch (self.overrideUserInterfaceStyle) {
        case UIUserInterfaceStyleLight:
            return UIStatusBarStyleDarkContent;
        case UIUserInterfaceStyleDark:
            return UIStatusBarStyleLightContent;
        default:
            return UIStatusBarStyleDefault;
    }
}

- (void)setOverrideUserInterfaceStyle:(UIUserInterfaceStyle)style {
    super.overrideUserInterfaceStyle = style;
    [self setNeedsStatusBarAppearanceUpdate];
}

#pragma mark - What is around it

- (UINavigationController *)navigationAround {
    UIViewController *parent = self.parentViewController;
    return [parent isKindOfClass:UINavigationController.class] ? (UINavigationController *)parent : nil;
}

- (void)showOrHideNavigationBar:(BOOL)animated {
    if (_navigation == nil) {
        return;
    }
    if (self.showsNavigationBar) {
        [AratuNavigation showBarOf:_navigation animated:animated];
    } else {
        [AratuNavigation hideBarOf:_navigation animated:animated];
    }
}

// It stays hidden under what is presented over this screen, and for another one that hides it too.
- (void)giveNavigationBarBack:(BOOL)animated {
    UIViewController *next = _navigation.topViewController;
    if (next != nil && ![next isKindOfClass:AratuViewController.class]) {
        [AratuNavigation showBarOf:_navigation animated:animated];
    }
}

- (BOOL)isPushed {
    UINavigationController *navigation = [self navigationAround];
    return navigation != nil && navigation.viewControllers.firstObject != self;
}

- (BOOL)isPresented {
    BOOL isPartOfAnother = self.parentViewController != nil && [self navigationAround] == nil;
    return !isPartOfAnother && self.presentingViewController != nil;
}

- (void)tellWhetherItCanLeave {
    [_app aratu_setCanLeave:self.onClose != nil || [self isPushed] || [self isPresented]];
}

- (void)leave {
    UINavigationController *navigation = [self navigationAround];
    if (self.onClose != nil) {
        self.onClose();
    } else if ([self isPushed] && navigation.topViewController == self) {
        [navigation popViewControllerAnimated:YES];
    } else if ([self isPresented]) {
        [self.presentingViewController dismissViewControllerAnimated:YES completion:nil];
    }
}

#pragma mark - What the app tells, in the middle of one of its turns

- (void)aratu_answer:(NSString *)json {
    dispatch_async(dispatch_get_main_queue(), ^{
        if (self.onAnswer != nil) {
            self.onAnswer(ValueOf(json));
        }
    });
}

- (void)aratu_leave {
    dispatch_async(dispatch_get_main_queue(), ^{
        [self leave];
    });
}

#pragma mark - Whether the app is active, visible or hidden

- (void)followScenes {
    _sceneState = UISceneActivationStateForegroundActive;
    NSArray<NSNotificationName> *names = @[
        UISceneDidActivateNotification,
        UISceneWillDeactivateNotification,
        UISceneWillEnterForegroundNotification,
        UISceneDidEnterBackgroundNotification,
    ];
    for (NSNotificationName name in names) {
        [NSNotificationCenter.defaultCenter addObserver:self
                                               selector:@selector(sceneChanged:)
                                                   name:name
                                                 object:nil];
    }
}

- (void)sceneChanged:(NSNotification *)notification {
    if (notification.object != _app.window.windowScene) {
        return;
    }
    if ([notification.name isEqual:UISceneDidActivateNotification]) {
        _sceneState = UISceneActivationStateForegroundActive;
    } else if ([notification.name isEqual:UISceneDidEnterBackgroundNotification]) {
        _sceneState = UISceneActivationStateBackground;
    } else {
        _sceneState = UISceneActivationStateForegroundInactive;
    }
    [self tellState];
}

- (void)becomes:(Appearance)appearance {
    _appearance = appearance;
    [self tellState];
}

- (void)tellState {
    BOOL isInForeground = _sceneState != UISceneActivationStateBackground;
    BOOL isActive = _sceneState == UISceneActivationStateForegroundActive;
    if (_appearance == AppearanceGone || !isInForeground) {
        [_app aratu_setState:AratuStateHidden];
    } else {
        BOOL isInUse = _appearance == AppearanceShown && isActive;
        [_app aratu_setState:isInUse ? AratuStateActive : AratuStateInactive];
    }
}

@end
