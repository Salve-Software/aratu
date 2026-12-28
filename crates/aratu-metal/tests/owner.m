// Opens the safe of the `services` example with a face, which the phone knows while this test runs.
#import "rows_test.h"

#import <notify.h>

static const char *const KNOWN_FACES = "com.apple.BiometricKit.enrollmentChanged";
static const char *const FACE_OF_OWNER = "com.apple.BiometricKit_Sim.pearl.match";

__attribute__((constructor)) static void haveFaceKnown(void) {
    int faces;
    notify_register_check(KNOWN_FACES, &faces);
    notify_set_state(faces, 1);
    notify_post(KNOWN_FACES);
}

static void runTests(void) {
    waitUntil(@"the app is open", ^BOOL { return elementLabeled(@"Notify now") != nil; });
    NSString *closed = @"Number of the safe, Asks for your face, Show";
    tap(closed);
    waitUntil(@"the system asks", ^BOOL {
        return UIApplication.sharedApplication.applicationState != UIApplicationStateActive;
    });
    check(@"and nothing is shown before", ^BOOL { return elementLabeled(closed) != nil; });
    waitUntil(@"the owner sees the number", ^BOOL {
        notify_post(FACE_OF_OWNER);
        return elementLabeled(@"Number of the safe, Asks for your face, 2580") != nil;
    });
}
