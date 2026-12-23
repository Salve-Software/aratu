// Tests the `services` example from inside its process: what it shows of the system, and the values
// it keeps for the next launch.
#import "../../aratu-metal/tests/app_test.h"

@interface PickedPhoto : NSObject
@property (strong) NSItemProvider *itemProvider;
@end

@implementation PickedPhoto
@end

@protocol PhotoPickerDelegate
- (void)picker:(id)picker didFinishPicking:(NSArray *)results;
@end

static UIViewController *presented(NSString *class) {
    UIViewController *shown = aratuView().window.rootViewController.presentedViewController;
    return [shown isKindOfClass:NSClassFromString(class)] ? shown : nil;
}

static void tap(NSString *label) {
    check([label stringByAppendingString:@" can be tapped"], ^BOOL {
        return [elementLabeled(label) accessibilityActivate];
    });
}

static void dismiss(NSString *class) {
    dispatch_sync(dispatch_get_main_queue(), ^{
        [presented(class) dismissViewControllerAnimated:NO completion:nil];
    });
    waitUntil(@"it is closed", ^BOOL { return presented(class) == nil; });
}

static PickedPhoto *photo(NSString *name, UIColor *color) {
    UIGraphicsImageRenderer *renderer =
        [[UIGraphicsImageRenderer alloc] initWithSize:CGSizeMake(8, 8)];
    NSData *png = [renderer PNGDataWithActions:^(UIGraphicsImageRendererContext *context) {
        [color setFill];
        [context fillRect:CGRectMake(0, 0, 8, 8)];
    }];
    NSString *path = [NSTemporaryDirectory() stringByAppendingPathComponent:name];
    [png writeToFile:path atomically:YES];
    PickedPhoto *photo = [PickedPhoto new];
    photo.itemProvider =
        [[NSItemProvider alloc] initWithContentsOfURL:[NSURL fileURLWithPath:path]];
    return photo;
}

static void choose(NSArray *photos) {
    NSString *picker = @"PHPickerViewController";
    tap(@"Choose up to 6 photos");
    waitUntil(@"the photo picker opens", ^BOOL { return presented(picker) != nil; });
    dispatch_sync(dispatch_get_main_queue(), ^{
        UIViewController *shown = presented(picker);
        id<PhotoPickerDelegate> delegate = [shown valueForKey:@"delegate"];
        [delegate picker:shown didFinishPicking:photos];
    });
    waitUntil(@"the photo picker closes", ^BOOL { return presented(picker) == nil; });
}

static void testFirstLaunch(void) {
    waitUntil(@"the app is open", ^BOOL { return elementLabeled(@"Opened 1 times") != nil; });
    tap(@"Copy a text");
    tap(@"Paste");
    waitUntil(@"the text is pasted", ^BOOL { return elementLabeled(@"Aratus pisonii") != nil; });
    for (NSString *row in @[ @"Share a link", @"Share a file" ]) {
        tap(row);
        waitUntil(@"the share sheet opens", ^BOOL {
            return presented(@"UIActivityViewController") != nil;
        });
        dismiss(@"UIActivityViewController");
    }
    choose(@[ photo(@"red.png", UIColor.redColor), photo(@"blue.png", UIColor.blueColor) ]);
    waitUntil(@"both photos are there", ^BOOL { return elementLabeled(@"2 chosen") != nil; });
    choose(@[]);
    check(@"cancelling keeps them", ^BOOL { return elementLabeled(@"2 chosen") != nil; });
}

static void testNextLaunch(void) {
    waitUntil(@"the first launch is remembered", ^BOOL {
        return elementLabeled(@"Opened 2 times") != nil;
    });
}

static void runTests(void) {
    if (getenv("NEXT_LAUNCH") == NULL) {
        testFirstLaunch();
    } else {
        testNextLaunch();
    }
}
