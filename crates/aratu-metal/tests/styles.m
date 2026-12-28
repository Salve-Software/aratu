// Tests a field with styles in the `notes` example, from inside its process: what the menu and the
// keys of the system do with them, what other apps get and give, and the steps back.
#import "app_test.h"
#import <objc/runtime.h>

// One of its own, so that that of the phone stays as it is.
static UIPasteboard *pasteboard;

@interface UIPasteboard (Own)
+ (UIPasteboard *)ownPasteboard;
@end

@implementation UIPasteboard (Own)
+ (UIPasteboard *)ownPasteboard {
    return pasteboard;
}
@end

static UITextView *page(void) {
    return (UITextView *)findView(aratuView(), ^BOOL(UIView *view) {
        return view.isFirstResponder && [view isKindOfClass:UITextView.class];
    });
}

static void onMain(void (^act)(void)) {
    dispatch_sync(dispatch_get_main_queue(), act);
}

static void activate(NSString *label) {
    onMain(^{
        [elementLabeled(label) accessibilityActivate];
    });
}

static void type(NSString *text) {
    onMain(^{
        [page() insertText:text];
    });
}

static void selectLetters(NSUInteger from, NSUInteger count) {
    onMain(^{
        page().selectedRange = NSMakeRange(from, count);
    });
}

static BOOL isOn(NSString *button) {
    UIAccessibilityElement *element = elementLabeled(button);
    return (element.accessibilityTraits & UIAccessibilityTraitSelected) != 0;
}

static void perform(SEL action) {
    onMain(^{
        if ([page() canPerformAction:action withSender:nil]) {
            [UIApplication.sharedApplication sendAction:action to:page() from:nil forEvent:nil];
        }
    });
}

static void waitForText(NSString *what, NSString *text) {
    waitUntil(what, ^BOOL {
        return [page().text isEqualToString:text];
    });
}

static NSString *copiedPage(void) {
    NSData *data = [pasteboard dataForPasteboardType:@"public.html"];
    return [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding];
}

static NSData *rtf(void) {
    UIFont *plain = [UIFont systemFontOfSize:17];
    UIFont *bold = [UIFont boldSystemFontOfSize:17];
    NSMutableAttributedString *text = [[NSMutableAttributedString alloc]
        initWithString:@"By "
            attributes:@{NSFontAttributeName: plain}];
    NSAttributedString *train = [[NSAttributedString alloc]
        initWithString:@"train"
            attributes:@{NSFontAttributeName: bold}];
    [text appendAttributedString:train];
    return [text dataFromRange:NSMakeRange(0, text.length)
            documentAttributes:@{NSDocumentTypeDocumentAttribute: NSRTFTextDocumentType}
                         error:nil];
}

static void runTests(void) {
    onMain(^{
        pasteboard = [UIPasteboard pasteboardWithUniqueName];
        Class kind = object_getClass(UIPasteboard.class);
        method_exchangeImplementations(
            class_getInstanceMethod(kind, @selector(generalPasteboard)),
            class_getInstanceMethod(kind, @selector(ownPasteboard)));
    });
    waitUntil(@"the notes are open", ^BOOL {
        return elementLabeled(@"New note") != nil;
    });
    activate(@"New note");
    waitUntil(@"a note is open", ^BOOL {
        return elementLabeled(@"Write something") != nil;
    });
    activate(@"Write something");
    waitUntil(@"it is written in", ^BOOL {
        return page() != nil;
    });
    type(@"Trip");
    waitForText(@"letters get there", @"Trip");
    selectLetters(0, 4);
    usleep(200000);
    check(@"the menu has the styles of the system", ^BOOL {
        return [page() canPerformAction:@selector(toggleBoldface:) withSender:nil];
    });
    perform(@selector(toggleBoldface:));
    waitUntil(@"its bold is that of the bar", ^BOOL {
        return isOn(@"Bold");
    });
    perform(@selector(copy:));
    waitUntil(@"others get the styles too", ^BOOL {
        return [pasteboard.string isEqualToString:@"Trip"]
            && [copiedPage() isEqualToString:@"<b>Trip</b>"];
    });
    perform(@selector(cut:));
    waitForText(@"what is cut is gone", @"");
    check(@"and may come back", ^BOOL {
        return page().undoManager.canUndo && !page().undoManager.canRedo;
    });
    onMain(^{
        [page().undoManager undo];
    });
    waitForText(@"it does with a step of the system", @"Trip");
    onMain(^{
        [page().undoManager redo];
    });
    waitForText(@"which is taken back too", @"");
    perform(@selector(paste:));
    waitForText(@"what was cut is pasted", @"Trip");
    waitUntil(@"with its style", ^BOOL {
        return isOn(@"Bold");
    });

    type(@"\n");
    onMain(^{
        [pasteboard setData:rtf() forPasteboardType:@"public.rtf"];
    });
    perform(@selector(paste:));
    waitForText(@"what a text view of the system copied is pasted", @"Trip\nBy train");
    waitUntil(@"with its bold end", ^BOOL {
        return isOn(@"Bold");
    });
    selectLetters(6, 0);
    waitUntil(@"and its plain start", ^BOOL {
        return !isOn(@"Bold");
    });

    selectLetters(0, 0);
    type(@"#");
    type(@" ");
    waitUntil(@"a sign and a blank make a heading", ^BOOL {
        return isOn(@"Heading") && [page().text isEqualToString:@"Trip\nBy train"];
    });
    onMain(^{
        [page() deleteBackward];
    });
    waitUntil(@"which is none after Delete at its start", ^BOOL {
        return !isOn(@"Heading") && [page().text isEqualToString:@"Trip\nBy train"];
    });

    selectLetters(13, 0);
    type(@"\n");
    type(@"[]");
    type(@" ");
    type(@"Map");
    waitUntil(@"a reader finds the box of a line", ^BOOL {
        return [[elementLabeled(@"Map") accessibilityValue] isEqualToString:@"0"];
    });
    activate(@"Map");
    waitUntil(@"and checks it", ^BOOL {
        return [[elementLabeled(@"Map") accessibilityValue] isEqualToString:@"1"];
    });
}
