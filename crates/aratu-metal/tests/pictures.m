// Takes the ticket of the `services` example out of it: to the clipboard, to the photos, which the phone
// lets it add to, and to another app.
#import "rows_test.h"

static BOOL isSheetOpen(void) {
    UIViewController *shown = aratuView().window.rootViewController.presentedViewController;
    return [shown isKindOfClass:UIActivityViewController.class];
}

static void runTests(void) {
    waitUntil(@"the app is open", ^BOOL { return elementLabeled(@"Notify now") != nil; });
    UIPasteboard.generalPasteboard.items = @[];
    tap(@"Copy a ticket");
    waitUntil(@"the ticket is on the clipboard", ^BOOL {
        return UIPasteboard.generalPasteboard.hasImages;
    });
    check(@"in the pixels of the phone", ^BOOL {
        CGImageRef ticket = UIPasteboard.generalPasteboard.image.CGImage;
        return CGImageGetWidth(ticket) == 320 * UIScreen.mainScreen.scale;
    });
    tap(@"Paste");
    waitUntil(@"a picture is no text", ^BOOL { return elementLabeled(@"Nothing to paste") != nil; });
    tap(@"Save a ticket");
    waitUntil(@"it is among the photos", ^BOOL {
        return elementLabeled(@"Among your photos") != nil;
    });
    tap(@"Share a ticket");
    waitUntil(@"the user chooses who gets it", ^BOOL { return isSheetOpen(); });
}
