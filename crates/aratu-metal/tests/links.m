// Opens an address of the web in the `services` example, as the system does once its site agrees.
#import "app_test.h"

static void runTests(void) {
    waitUntil(@"the app is open", ^BOOL { return elementLabeled(@"Notify now") != nil; });
    NSString *address = @"https://services.aratu.example/boats/3";
    check(@"the system gives the app an address", ^BOOL {
        NSUserActivity *activity =
            [[NSUserActivity alloc] initWithActivityType:NSUserActivityTypeBrowsingWeb];
        activity.webpageURL = [NSURL URLWithString:address];
        UIScene *scene = UIApplication.sharedApplication.connectedScenes.anyObject;
        [scene.delegate scene:scene continueUserActivity:activity];
        return YES;
    });
    waitUntil(@"the app is told", ^BOOL {
        return elementLabeled([@"Opened by " stringByAppendingString:address]) != nil;
    });
}
