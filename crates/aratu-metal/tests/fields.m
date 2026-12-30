// Tests the `form` example from inside its process: where taps put the caret, what they select, what
// a reader is told, and that nothing of the hidden field of UIKit is seen.
#import <dlfcn.h>

#import "app_test.h"
#import "touches.h"

static const CGFloat PADDING = 12;
static const CGFloat IN_FIRST_WORD = 24;
static const CGFloat BALL_OF_UIKIT = 7;
static const int SETTLING = 600000;
static NSString *const WORDS = @"Hello there friend";

static UIView<UITextInput> *editor(void) {
    return (UIView<UITextInput> *)findView(aratuView(), ^BOOL(UIView *view) {
        return view.isFirstResponder && [view conformsToProtocol:@protocol(UITextInput)];
    });
}

static NSRange selected(void) {
    UIView<UITextInput> *field = editor();
    UITextPosition *start = field.beginningOfDocument;
    NSInteger from = [field offsetFromPosition:start toPosition:field.selectedTextRange.start];
    NSInteger to = [field offsetFromPosition:start toPosition:field.selectedTextRange.end];
    return NSMakeRange((NSUInteger)from, (NSUInteger)(to - from));
}

static BOOL isInMenu(NSString *action) {
    for (UIScene *scene in UIApplication.sharedApplication.connectedScenes) {
        for (UIWindow *window in ((UIWindowScene *)scene).windows) {
            UIView *found = findView(window, ^BOOL(UIView *view) {
                return [view isKindOfClass:UILabel.class] && view.alpha > 0
                    && [((UILabel *)view).text isEqualToString:action];
            });
            if (found) {
                return YES;
            }
        }
    }
    return NO;
}

static UIWindow *window(void) {
    __block UIWindow *window;
    dispatch_sync(dispatch_get_main_queue(), ^{
        window = aratuView().window;
    });
    return window;
}

static CGPoint inFirstWord(NSString *label) {
    __block CGRect frame;
    dispatch_sync(dispatch_get_main_queue(), ^{
        frame = [elementLabeled(label) accessibilityFrame];
    });
    return CGPointMake(CGRectGetMinX(frame) + PADDING + IN_FIRST_WORD, CGRectGetMidY(frame));
}

static void hold(CGPoint point) {
    enum { LONG_TOUCH = 800000 };
    UIWindow *over = window();
    __block UITouch *touch;
    dispatch_sync(dispatch_get_main_queue(), ^{
        touch = touchDown(over, point);
    });
    usleep(LONG_TOUCH);
    dispatch_sync(dispatch_get_main_queue(), ^{
        sendTouch(touch, point, UITouchPhaseEnded);
    });
    usleep(SETTLING);
}

// The handle of UIKit has a larger ball than ours, over the start of what is selected.
static BOOL hasForeignHandle(CGPoint in) {
    CGFloat start = in.x - IN_FIRST_WORD;
    CGFloat center = in.y - editor().frame.size.height / 2 - BALL_OF_UIKIT / 2;
    int beside = brightnessAt(CGPointMake(start - BALL_OF_UIKIT, center));
    int empty = brightnessAt(CGPointMake(start + 200, center));
    return abs(beside - empty) > 3;
}

static void (*setReaders)(int);

static void turnReadersOff(void) {
    setReaders(0);
}

// UIKit knows what its own fields are to a reader only while the phone has one on.
static void turnReadersOn(void) {
    void *library = dlopen("/usr/lib/libAccessibility.dylib", RTLD_NOW);
    int (*areOn)(void) = (int (*)(void))dlsym(library, "_AXSApplicationAccessibilityEnabled");
    setReaders = (void (*)(int))dlsym(library, "_AXSApplicationAccessibilitySetEnabled");
    if (!areOn()) {
        setReaders(1);
        atexit(turnReadersOff);
    }
}

static UIAccessibilityTraits traitsOf(NSString *label) {
    return elementLabeled(label).accessibilityTraits;
}

static void runTests(void) {
    waitUntil(@"the form is open", ^BOOL {
        return elementLabeled(@"Your name") != nil;
    });
    dispatch_sync(dispatch_get_main_queue(), ^{
        turnReadersOn();
    });
    waitUntil(@"a field is one to a reader too", ^BOOL {
        UIAccessibilityTraits field = [UITextField new].accessibilityTraits;
        return field != 0 && traitsOf(@"Your name") == field;
    });
    hold(inFirstWord(@"Your name"));
    check(@"a finger that stays in an empty field may paste", ^BOOL {
        return isInMenu(@"Paste") || isInMenu(@"AutoFill");
    });
    dispatch_sync(dispatch_get_main_queue(), ^{
        [editor() insertText:WORDS];
    });
    waitUntil(@"the words get to the field", ^BOOL {
        return [[elementLabeled(@"Your name") accessibilityValue] isEqualToString:WORDS];
    });
    check(@"a reader hears which one is written in", ^BOOL {
        return traitsOf(@"Your name") == editor().accessibilityTraits
            && traitsOf(@"Your name") != traitsOf(@"A message");
    });
    tap(window(), inFirstWord(@"A message"));
    usleep(SETTLING);

    CGPoint in = inFirstWord(@"Your name");
    __block NSUInteger furthest = 0;
    tap(window(), in);
    for (int frame = 0; frame < 30; frame++) {
        usleep(16000);
        dispatch_sync(dispatch_get_main_queue(), ^{
            furthest = MAX(furthest, NSMaxRange(selected()));
        });
    }
    check(@"a tap puts the caret at the end of the word, and never past it", ^BOOL {
        return NSEqualRanges(selected(), NSMakeRange(5, 0)) && furthest == 5;
    });
    hold(in);
    check(@"a finger that stays among words brings no menu", ^BOOL {
        return !isInMenu(@"Select") && !isInMenu(@"Paste");
    });

    tap(window(), inFirstWord(@"A message"));
    usleep(SETTLING);
    tapTwice(window(), in);
    waitUntil(@"two taps select a word, in a field without the focus", ^BOOL {
        return NSEqualRanges(selected(), NSMakeRange(0, 5)) && isInMenu(@"Cut");
    });
    usleep(SETTLING);
    check(@"the handles are ours", ^BOOL {
        return NSEqualRanges(selected(), NSMakeRange(0, 5)) && !hasForeignHandle(in);
    });
}
