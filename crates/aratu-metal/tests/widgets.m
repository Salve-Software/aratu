// Tests the `shopping` example from inside its process: an item goes to the widget in the folder that both have, and
// WidgetKit is loaded only then. The widget itself is drawn in a process of its own.
#import "app_test.h"
#import "touches.h"
#import <dlfcn.h>

static NSString *const FIELD = @"Add an item";

static NSString *itemsOfTheWidget(void) {
    NSString *group = NSBundle.mainBundle.infoDictionary[@"AratuGroup"];
    NSURL *folder =
        [NSFileManager.defaultManager containerURLForSecurityApplicationGroupIdentifier:group];
    NSURL *file = [folder URLByAppendingPathComponent:@"widgets/items.json"];
    return [NSString stringWithContentsOfURL:file encoding:NSUTF8StringEncoding error:nil];
}

static UITextField *field(void) {
    return (UITextField *)findView(aratuView(), ^BOOL(UIView *view) {
        return view.isFirstResponder && [view isKindOfClass:UITextField.class];
    });
}

static BOOL isTold(void) {
    return dlsym(RTLD_DEFAULT, "aratu_draw_widgets_again") != NULL;
}

static void runTests(void) {
    waitUntil(@"the list is there", ^BOOL { return elementLabeled(FIELD) != nil; });
    __block CGRect frame;
    __block UIWindow *window;
    dispatch_sync(dispatch_get_main_queue(), ^{
        window = aratuView().window;
        frame = [elementLabeled(FIELD) accessibilityFrame];
    });
    tap(window, CGPointMake(CGRectGetMidX(frame), CGRectGetMidY(frame)));
    waitUntil(@"its field has the focus", ^BOOL { return field() != nil; });
    dispatch_sync(dispatch_get_main_queue(), ^{
        [field() insertText:@"Milk"];
        [field().delegate textFieldShouldReturn:field()];
    });
    waitUntil(@"the item is in the list", ^BOOL { return elementLabeled(@"Milk") != nil; });
    waitUntil(@"the widget has it", ^BOOL { return [itemsOfTheWidget() containsString:@"Milk"]; });
    waitUntil(@"and is told of it", ^BOOL { return isTold(); });
}
