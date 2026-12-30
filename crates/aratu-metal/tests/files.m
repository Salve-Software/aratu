// Keeps a file of the `services` example, and picks some for it. The screens for both are of another
// process of the system, so this test answers in their place.
#import "rows_test.h"

// One that fills the screen takes the view of the app out of its window.
static UIViewController *screenOverTheApp(void) {
    UIWindowScene *scene = (UIWindowScene *)UIApplication.sharedApplication.connectedScenes.anyObject;
    return scene.keyWindow.rootViewController.presentedViewController;
}

static UIDocumentPickerViewController *picker(void) {
    UIViewController *shown = screenOverTheApp();
    BOOL isPicker = [shown isKindOfClass:UIDocumentPickerViewController.class];
    return isPicker ? (UIDocumentPickerViewController *)shown : nil;
}

static void openPicker(NSString *row) {
    reveal(row);
    check([row stringByAppendingString:@" is tapped"], ^BOOL {
        return [elementLabeled(row) accessibilityActivate];
    });
    waitUntil(@"a screen of the system opens", ^BOOL {
        return picker() != nil && !picker().isBeingPresented;
    });
}

static void answer(NSArray<NSURL *> *files) {
    dispatch_sync(dispatch_get_main_queue(), ^{
        UIDocumentPickerViewController *shown = picker();
        if (files) {
            [shown.delegate documentPicker:shown didPickDocumentsAtURLs:files];
        } else {
            [shown.delegate documentPickerWasCancelled:shown];
        }
        [shown dismissViewControllerAnimated:YES completion:nil];
    });
}

static void waitForMessage(NSString *what, NSString *message) {
    waitUntil(what, ^BOOL { return elementLabeled(message) != nil; });
    waitUntil(@"the screen of the system is gone", ^BOOL { return picker() == nil; });
}

static NSURL *fileOfTest(NSString *name) {
    NSURL *file = [NSFileManager.defaultManager.temporaryDirectory URLByAppendingPathComponent:name];
    [@"low" writeToURL:file atomically:YES encoding:NSUTF8StringEncoding error:nil];
    return file;
}

static void runTests(void) {
    waitUntil(@"the app is open", ^BOOL { return elementLabeled(@"Notify now") != nil; });
    openPicker(@"Keep a shopping list");
    answer(@[ fileOfTest(@"of the user") ]);
    waitForMessage(@"the app hears that it was kept", @"Kept");
    openPicker(@"Keep a shopping list");
    answer(nil);
    waitForMessage(@"and that it was not", @"Not kept");

    NSString *pick = @"Pick files, PDF, texts and pictures";
    openPicker(pick);
    NSURL *tides = fileOfTest(@"Tides.txt"), *boats = fileOfTest(@"Boats.txt");
    answer(@[ tides, boats ]);
    waitForMessage(@"the app gets the files", @"Tides.txt of 3 bytes, Boats.txt of 3 bytes");
    check(@"which are its own", ^BOOL {
        return ![NSFileManager.defaultManager fileExistsAtPath:tides.path];
    });
    openPicker(pick);
    answer(nil);
    waitUntil(@"and none from who picks nothing", ^BOOL {
        return picker() == nil && elementLabeled(pick) != nil;
    });

    tap(@"Look at a letter, As the phone shows it");
    waitUntil(@"the phone shows a letter", ^BOOL {
        UIViewController *shown = screenOverTheApp();
        return [shown isKindOfClass:NSClassFromString(@"QLPreviewController")]
            && !shown.isBeingPresented;
    });
    dispatch_sync(dispatch_get_main_queue(), ^{
        [screenOverTheApp() dismissViewControllerAnimated:YES completion:nil];
    });
    waitUntil(@"until the user has read it", ^BOOL { return screenOverTheApp() == nil; });
}
