// The app in Swift of `examples/notes/ios`, which shows screens of Aratu among its own.
#import "../app_test.h"
#import "../touches.h"

enum { PACKING_LIST, ALL_NOTES, SHEET, TWO, SWIFT_UI };

static UINavigationController *navigation(void) {
    UIWindowScene *scene = (UIWindowScene *)UIApplication.sharedApplication.connectedScenes.anyObject;
    return (UINavigationController *)scene.windows.firstObject.rootViewController;
}

static UITableView *table(void) {
    return (UITableView *)navigation().viewControllers.firstObject.view;
}

static void chooseRow(int row) {
    NSIndexPath *path = [NSIndexPath indexPathForRow:row inSection:0];
    [table().delegate tableView:table() didSelectRowAtIndexPath:path];
}

__unused static NSString *detailOfRow(int row) {
    UITableViewCell *cell = [table() cellForRowAtIndexPath:[NSIndexPath indexPathForRow:row inSection:0]];
    return ((UIListContentConfiguration *)cell.contentConfiguration).secondaryText;
}

__unused static BOOL isAratu(UIViewController *controller) {
    return [NSStringFromClass(controller.class) isEqualToString:@"AratuViewController"];
}

static UIAccessibilityElement *elementIn(UIView *view, NSString *prefix) {
    for (UIAccessibilityElement *element in elementsIn(view)) {
        if ([element isKindOfClass:UIAccessibilityElement.class]
            && [element.accessibilityLabel hasPrefix:prefix]) {
            return element;
        }
    }
    return nil;
}

__unused static BOOL activate(UIView *view, NSString *prefix) {
    return [elementIn(view, prefix) accessibilityActivate];
}

static void waitForTheList(void) {
    waitUntil(@"the list of the trip is back, with its bar", ^BOOL {
        UINavigationController *around = navigation();
        return around.viewControllers.count == 1 && around.presentedViewController == nil
            && !around.navigationBarHidden;
    });
    waitUntil(@"nothing is left of the screen", ^BOOL { return aratuView() == nil; });
}
