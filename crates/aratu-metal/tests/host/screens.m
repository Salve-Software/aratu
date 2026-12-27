// Opens screens of Aratu in the app of `trip.h`: pushed, in a sheet, two at once, and from SwiftUI.
#import "trip.h"

static NSString *title;

static void writeNote(UIView *view) {
    title = [NSString stringWithFormat:@"Tides %.0f", NSDate.date.timeIntervalSince1970 * 1000];
    waitUntil(@"there is a button for a note", ^BOOL { return activate(view, @"New note"); });
    waitUntil(@"the title is written", ^BOOL {
        UIAccessibilityElement *field = elementIn(view, @"Title");
        [field accessibilityActivate];
        UIView *editor =
            findView(view, ^BOOL(UIView *inside) { return inside.isFirstResponder; });
        if (editor && field.accessibilityValue.length == 0) {
            [(id<UIKeyInput>)editor insertText:title];
        }
        return [field.accessibilityValue isEqualToString:title];
    });
    check(@"the way back in the app is taken", ^BOOL { return activate(view, @"Back"); });
    waitUntil(@"the note has a row", ^BOOL { return elementIn(view, title) != nil; });
}

static void testPushed(void) {
    check(@"all notes are opened", ^BOOL {
        chooseRow(ALL_NOTES);
        return YES;
    });
    waitUntil(@"they fill the window without the bar of UIKit", ^BOOL {
        UIView *view = aratuView();
        return isAratu(navigation().topViewController) && navigation().navigationBarHidden
            && CGRectEqualToRect(view.bounds, view.window.bounds) && elementIn(view, @"New note");
    });
    writeNote(aratuView());
    check(@"the first screen has a way back too", ^BOOL { return activate(aratuView(), @"Back"); });
    waitForTheList();
}

static void testAnswer(void) {
    check(@"a note is asked for", ^BOOL {
        chooseRow(PACKING_LIST);
        return YES;
    });
    waitUntil(@"the note is chosen", ^BOOL { return activate(aratuView(), title); });
    waitForTheList();
    waitUntil(@"the list of the trip has it", ^BOOL {
        return [detailOfRow(PACKING_LIST) isEqualToString:title];
    });
}

static void testSheet(void) {
    check(@"the notes are opened in a sheet", ^BOOL {
        chooseRow(SHEET);
        return YES;
    });
    waitUntil(@"they are in it", ^BOOL {
        return isAratu(navigation().presentedViewController) && elementIn(aratuView(), title);
    });
    waitUntil(@"it is closed", ^BOOL { return activate(aratuView(), @"Back"); });
    waitForTheList();
}

static void testTwo(void) {
    check(@"two are opened at once", ^BOOL {
        chooseRow(TWO);
        return YES;
    });
    __block NSArray<UIView *> *views;
    waitUntil(@"both show the notes", ^BOOL {
        NSMutableArray<UIView *> *found = [NSMutableArray array];
        for (UIViewController *child in navigation().topViewController.childViewControllers) {
            if (elementIn(child.view, title)) {
                [found addObject:child.view];
            }
        }
        views = found;
        return found.count == 2;
    });
    check(@"neither has a way back, as it is a part of a screen", ^BOOL {
        return !elementIn(views[0], @"Back") && !elementIn(views[1], @"Back")
            && !navigation().navigationBarHidden;
    });
    writeNote(views[0]);
    waitUntil(@"what is written in one is in the other", ^BOOL {
        return elementIn(views[1], title) != nil;
    });
    views = nil;
    check(@"both are left", ^BOOL {
        return [navigation() popViewControllerAnimated:YES] != nil;
    });
    waitForTheList();
}

static void testSwiftUI(void) {
    check(@"the screen in SwiftUI is opened", ^BOOL {
        chooseRow(SWIFT_UI);
        return YES;
    });
    __block UIView *button;
    waitUntil(@"its button is there", ^BOOL {
        button = findView(navigation().topViewController.view, ^BOOL(UIView *view) {
            return [view isKindOfClass:UICollectionViewCell.class] && view.window != nil;
        });
        return button != nil && navigation().transitionCoordinator == nil;
    });
    __block UIWindow *window;
    __block CGPoint middle;
    dispatch_sync(dispatch_get_main_queue(), ^{
        window = button.window;
        CGRect frame = [button convertRect:button.bounds toView:nil];
        middle = CGPointMake(CGRectGetMidX(frame), CGRectGetMidY(frame));
    });
    tap(window, middle);
    waitUntil(@"a search is there, and it is closed", ^BOOL {
        UIAccessibilityElement *search = elementIn(aratuView(), @"Search");
        return [search.accessibilityValue isEqualToString:@"beach"]
            && activate(aratuView(), @"Back");
    });
    waitUntil(@"SwiftUI is back", ^BOOL { return aratuView() == nil; });
}

static void runTests(void) {
    waitUntil(@"the list of the trip is there", ^BOOL { return table().visibleCells.count > 0; });
    testPushed();
    testAnswer();
    testSheet();
    testTwo();
    testSwiftUI();
}
