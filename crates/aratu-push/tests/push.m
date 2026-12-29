// Runs inside the `push` example, while `test.sh` sends what this asks for. The phone allows notifications
// without asking its user, as they are quiet ones.
#import "../../aratu-metal/tests/app_test.h"
#import <UserNotifications/UserNotifications.h>

@interface UNNotificationResponse (OfATest)
+ (instancetype)responseWithNotification:(UNNotification *)notification
                        actionIdentifier:(NSString *)action;
@end

static BOOL hasElementWith(NSString *text) {
    for (id element in elementsIn(aratuView())) {
        if ([[element accessibilityLabel] containsString:text]) {
            return YES;
        }
    }
    return NO;
}

static UNNotification *shown(NSString *start) {
    __block UNNotification *found = nil;
    dispatch_semaphore_t isKnown = dispatch_semaphore_create(0);
    [UNUserNotificationCenter.currentNotificationCenter
        getDeliveredNotificationsWithCompletionHandler:^(NSArray<UNNotification *> *all) {
            for (UNNotification *one in all) {
                if ([one.request.content.title hasPrefix:start]) {
                    found = one;
                }
            }
            dispatch_semaphore_signal(isKnown);
        }];
    dispatch_semaphore_wait(isKnown, DISPATCH_TIME_FOREVER);
    return found;
}

static void ask(NSString *what) {
    printf("send %s\n", what.UTF8String);
}

static void waitUntilShown(NSString *title) {
    for (int attempt = 0; attempt < 200 && !shown(title); attempt++) {
        usleep(50000);
    }
    check([title stringByAppendingString:@" is shown"], ^BOOL { return shown(title) != nil; });
}

static void tapOn(NSString *title) {
    UNNotification *notification = shown(title);
    check([@"a tap on " stringByAppendingString:title], ^BOOL {
        UNUserNotificationCenter *center = UNUserNotificationCenter.currentNotificationCenter;
        UNNotificationResponse *response = [UNNotificationResponse
            responseWithNotification:notification
                    actionIdentifier:UNNotificationDefaultActionIdentifier];
        [center.delegate userNotificationCenter:center
                 didReceiveNotificationResponse:response
                          withCompletionHandler:^{
                          }];
        return YES;
    });
}

static void runTests(void) {
    waitUntil(@"the app is open", ^BOOL { return elementLabeled(@"No news yet") != nil; });
    if (getenv("NEXT_LAUNCH")) {
        check(@"the app has worked without a screen", ^BOOL {
            return shown(@"The tide is ") != nil;
        });
        [UNUserNotificationCenter.currentNotificationCenter removeAllDeliveredNotifications];
        return;
    }
    __block BOOL isAllowed = NO;
    UNUserNotificationCenter *center = UNUserNotificationCenter.currentNotificationCenter;
    [center requestAuthorizationWithOptions:UNAuthorizationOptionAlert | UNAuthorizationOptionBadge
                                            | UNAuthorizationOptionProvisional
                          completionHandler:^(BOOL granted, __unused NSError *error) {
                              isAllowed = granted;
                          }];
    waitUntil(@"notifications are allowed", ^BOOL { return isAllowed; });

    check(@"the system tells a token", ^BOOL {
        const unsigned char token[] = {0x80, 0xf3, 0x0a};
        UIApplication *app = UIApplication.sharedApplication;
        [app.delegate application:app
            didRegisterForRemoteNotificationsWithDeviceToken:[NSData dataWithBytes:token length:3]];
        return YES;
    });
    // With a network, that of Apple comes soon and takes its place.
    waitUntil(@"the app has it", ^BOOL {
        return hasElementWith(@"Token, ") && !hasElementWith(@"None yet");
    });

    ask(@"--data tide=high");
    waitUntil(@"one for the app alone is in it", ^BOOL {
        return hasElementWith(@"The tide is high");
    });
    check(@"it is no notification while the app is open", ^BOOL {
        return !shown(@"The tide is ");
    });
    ask(@"--badge 3");
    waitUntil(@"the number is on the icon", ^BOOL {
        id count = [UIApplication.sharedApplication valueForKey:@"applicationIconBadgeNumber"];
        return [count integerValue] == 3;
    });
    ask(@"--body Low");
    waitUntil(@"one without a title is in the app", ^BOOL { return hasElementWith(@"Low"); });
    ask(@"Aurora");
    waitUntil(@"a message is in the app", ^BOOL { return hasElementWith(@"Aurora"); });
    waitUntilShown(@"Aurora");
    tapOn(@"Aurora");
    waitUntil(@"its boat is open", ^BOOL {
        return hasElementWith(@"At berth 7, until the tide turns.");
    });

    [center removeAllDeliveredNotifications];
    ask(@"Aurora");
    ask(@"Boreas");
    waitUntilShown(@"Boreas");
    check(@"nobody is told of the boat that they look at", ^BOOL { return !shown(@"Aurora"); });
}
