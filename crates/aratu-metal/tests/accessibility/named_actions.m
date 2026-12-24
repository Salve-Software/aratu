// Deletes a note of the `notes` example with the action that VoiceOver offers for its row.
#import "../app_test.h"

static NSString *title;

static UIAccessibilityElement *row(void) {
    for (UIAccessibilityElement *element in elementsIn(aratuView())) {
        if ([element.accessibilityLabel hasPrefix:title]) {
            return element;
        }
    }
    return nil;
}

static UIView *editor(void) {
    return findView(aratuView(), ^BOOL(UIView *view) { return view.isFirstResponder; });
}

static void testWriting(void) {
    title = [NSString stringWithFormat:@"Tides %.0f", NSDate.date.timeIntervalSince1970];
    waitUntil(@"there is a button for a note", ^BOOL {
        return [elementLabeled(@"New note") accessibilityActivate];
    });
    waitUntil(@"the title is written in", ^BOOL {
        return [elementLabeled(@"Title") accessibilityActivate] && editor();
    });
    waitUntil(@"the title is there", ^BOOL {
        UIAccessibilityElement *field = elementLabeled(@"Title");
        if (field.accessibilityValue.length == 0) {
            [(id<UIKeyInput>)editor() insertText:title];
        }
        return [field.accessibilityValue isEqualToString:title];
    });
    check(@"the way back is taken", ^BOOL {
        return [elementLabeled(@"Back") accessibilityActivate];
    });
    waitUntil(@"the note has a row", ^BOOL { return row() && !elementLabeled(@"Back"); });
}

static void runTests(void) {
    testWriting();
    __block UIAccessibilityCustomAction *delete;
    check(@"the row offers to delete it, and nothing else", ^BOOL {
        delete = row().accessibilityCustomActions.firstObject;
        return row().accessibilityCustomActions.count == 1
            && [delete.name isEqualToString:@"Delete"];
    });
    check(@"the button for a note offers nothing", ^BOOL {
        return elementLabeled(@"New note").accessibilityCustomActions.count == 0;
    });
    check(@"the action is done", ^BOOL { return delete.actionHandler(delete); });
    waitUntil(@"the note is gone", ^BOOL { return elementLabeled(@"New note") && !row(); });
}
