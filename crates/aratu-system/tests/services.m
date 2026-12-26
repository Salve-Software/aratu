// Tests the `services` example from inside its process: what it shows of the system, its
// notifications, and the values it keeps for the next launch.
#import <UserNotifications/UserNotifications.h>

#import "../../aratu-metal/tests/app_test.h"

@interface PickedPhoto : NSObject
@property (strong) NSItemProvider *itemProvider;
@end

@implementation PickedPhoto
@end

@protocol PhotoPickerDelegate
- (void)picker:(id)picker didFinishPicking:(NSArray *)results;
@end

// UserNotifications makes the real one only when the user taps.
@interface TapOnNotification : NSObject
@property (strong) UNNotification *notification;
@end

@implementation TapOnNotification
@end

static UIViewController *presented(NSString *class) {
    UIViewController *shown = aratuView().window.rootViewController.presentedViewController;
    return [shown isKindOfClass:NSClassFromString(class)] ? shown : nil;
}

static BOOL scroll(UIAccessibilityScrollDirection direction) {
    __block BOOL scrolled = NO;
    dispatch_sync(dispatch_get_main_queue(), ^{
        for (id element in aratuView().accessibilityElements) {
            scrolled = scrolled || [element accessibilityScroll:direction];
        }
    });
    usleep(600000);
    return scrolled;
}

static BOOL isShown(NSString *label) {
    __block BOOL shown = NO;
    dispatch_sync(dispatch_get_main_queue(), ^{ shown = elementLabeled(label) != nil; });
    return shown;
}

static void reveal(NSString *label) {
    while (!isShown(label) && scroll(UIAccessibilityScrollDirectionUp)) {
    }
    while (!isShown(label) && scroll(UIAccessibilityScrollDirectionDown)) {
    }
}

static void tap(NSString *label) {
    reveal(label);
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

static UNUserNotificationCenter *center(void) {
    return [UNUserNotificationCenter currentNotificationCenter];
}

static void allowQuietNotifications(void) {
    dispatch_semaphore_t answered = dispatch_semaphore_create(0);
    UNAuthorizationOptions options = UNAuthorizationOptionAlert | UNAuthorizationOptionSound
        | UNAuthorizationOptionProvisional;
    [center() requestAuthorizationWithOptions:options
                            completionHandler:^(BOOL granted, __unused NSError *error) {
        if (!granted) {
            fail(@"quiet notifications are not allowed");
        }
        dispatch_semaphore_signal(answered);
    }];
    dispatch_semaphore_wait(answered, DISPATCH_TIME_FOREVER);
}

static UNNotification *deliveredNotification(void) {
    __block UNNotification *delivered = nil;
    dispatch_semaphore_t answered = dispatch_semaphore_create(0);
    [center() getDeliveredNotificationsWithCompletionHandler:^(NSArray *notifications) {
        delivered = notifications.firstObject;
        dispatch_semaphore_signal(answered);
    }];
    dispatch_semaphore_wait(answered, DISPATCH_TIME_FOREVER);
    return delivered;
}

static UNNotification *waitForNotification(NSString *what) {
    UNNotification *delivered = nil;
    for (int attempt = 0; attempt < 160 && delivered == nil; attempt++) {
        usleep(50000);
        delivered = deliveredNotification();
    }
    check(what, ^BOOL {
        return [delivered.request.content.title isEqualToString:@"High tide"]
            && [delivered.request.identifier isEqualToString:@"tide"];
    });
    return delivered;
}

static void testNotifications(void) {
    allowQuietNotifications();
    tap(@"Notify now");
    UNNotification *notification = waitForNotification(@"the notification is shown");
    check(@"a tap on it opens the app with its link", ^BOOL {
        TapOnNotification *response = [TapOnNotification new];
        response.notification = notification;
        [center().delegate userNotificationCenter:center()
                   didReceiveNotificationResponse:(UNNotificationResponse *)response
                            withCompletionHandler:^{}];
        return YES;
    });
    waitUntil(@"the app got the link", ^BOOL {
        return elementLabeled(@"Opened by aratu-services://tide") != nil;
    });

    tap(@"Cancel it");
    tap(@"Notify in 5 seconds");
    check(@"it is not shown at once", ^BOOL { return deliveredNotification() == nil; });
    waitForNotification(@"it is shown later");
    tap(@"Cancel it");
}

static void testFirstLaunch(void) {
    waitUntil(@"the app is open", ^BOOL { return elementLabeled(@"Opened 1 times") != nil; });
    check(@"the system tells which apps there are", ^BOOL {
        return elementLabeled(@"Open a map, There is an app for it") != nil
            && elementLabeled(@"Call a boat, No app for it") != nil;
    });
    tap(@"Call a boat, No app for it");
    waitUntil(@"it tells that no app opened the address", ^BOOL {
        return elementLabeled(@"No app opened it") != nil;
    });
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
        testNotifications();
    } else {
        testNextLaunch();
    }
}
