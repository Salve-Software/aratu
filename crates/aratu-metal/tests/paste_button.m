// Tests the `components` example from inside its process: the button that pastes is the one of UIKit, as
// large and in the colors of the theme, and what it hands over gets to the app. The items are of the test,
// and nothing on the clipboard is read. No test can tap it: UIKit takes only the finger of a person.
#import "app_test.h"

static UIPasteControl *buttonThatShows(UIPasteControlDisplayMode mode) {
    return (UIPasteControl *)findView(aratuView(), ^BOOL(UIView *view) {
        return [view isKindOfClass:UIPasteControl.class]
            && ((UIPasteControl *)view).configuration.displayMode == mode;
    });
}

static UIPasteControl *pasteButton(void) {
    return buttonThatShows(UIPasteControlDisplayModeLabelOnly);
}

static BOOL openPage(NSString *name) {
    UIAccessibilityElement *row = elementLabeled(name);
    if (row && CGRectContainsRect(aratuView().bounds, row.accessibilityFrame)) {
        return [row accessibilityActivate];
    }
    [elementLabeled(@"Actions") ?: row accessibilityScroll:UIAccessibilityScrollDirectionDown];
    return NO;
}

static CGFloat shareOf(UIColor *color, NSUInteger channel) {
    CGFloat channels[4] = {0};
    [color getRed:&channels[0] green:&channels[1] blue:&channels[2] alpha:&channels[3]];
    return channels[channel];
}

// UIKit does not paste from a button that something is drawn over.
static BOOL isCovered(CALayer *button, CALayer *by, BOOL *isPast) {
    if (by.hidden || by.opacity == 0) {
        return NO;
    }
    if (by == button) {
        *isPast = YES;
        return NO;
    }
    BOOL isSeen = by.contents || (by.backgroundColor && CGColorGetAlpha(by.backgroundColor) > 0);
    CGRect place = [button convertRect:button.bounds toLayer:by];
    if (*isPast && isSeen && CGRectIntersectsRect(by.bounds, place)) {
        return YES;
    }
    for (CALayer *inside in by.sublayers) {
        if (isCovered(button, inside, isPast)) {
            return YES;
        }
    }
    return NO;
}

static void runTests(void) {
    waitUntil(@"the page with the button opens", ^BOOL { return openPage(@"Paste button"); });
    waitUntil(@"UIKit draws the button", ^BOOL {
        return pasteButton().bounds.size.height == 48 && pasteButton().bounds.size.width > 60;
    });
    check(@"it has words alone, on the color of a second button", ^BOOL {
        UIPasteControlConfiguration *look = pasteButton().configuration;
        return look.cornerRadius > 0
            && shareOf(look.baseBackgroundColor, 3) == 1
            && fabs(shareOf(look.baseBackgroundColor, 0) - shareOf(look.baseForegroundColor, 0)) > 0.4;
    });
    check(@"another one has an icon alone, in a circle", ^BOOL {
        UIPasteControl *icon = buttonThatShows(UIPasteControlDisplayModeIconOnly);
        CGSize size = icon.bounds.size;
        return size.width == 48 && size.height == 48 && icon.configuration.cornerRadius == 24;
    });
    check(@"nothing is drawn over it", ^BOOL {
        BOOL isPast = NO;
        return !isCovered(pasteButton().layer, aratuView().window.layer, &isPast) && isPast;
    });
    dispatch_sync(dispatch_get_main_queue(), ^{
        id<UIPasteConfigurationSupporting> target = pasteButton().target;
        NSItemProvider *picture = [[NSItemProvider alloc] initWithObject:[UIColor redColor]];
        NSItemProvider *text = [[NSItemProvider alloc] initWithObject:@"314159"];
        [target pasteItemProviders:@[ picture, text ]];
    });
    waitUntil(@"the text among what it hands over gets to the field", ^BOOL {
        return [[elementLabeled(@"Code") accessibilityValue] isEqualToString:@"314159"];
    });
}
