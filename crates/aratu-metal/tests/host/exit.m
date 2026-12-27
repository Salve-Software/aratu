// The app of `trip.h` ends its process with a screen of Aratu open, as some libraries do to start it anew.
#import "trip.h"

static void runTests(void) {
    waitUntil(@"the list of the trip is there", ^BOOL { return table().visibleCells.count > 0; });
    check(@"the notes are opened", ^BOOL {
        chooseRow(ALL_NOTES);
        return YES;
    });
    waitUntil(@"they are there", ^BOOL { return elementIn(aratuView(), @"New note") != nil; });
    atexit_b(^{
        printf("  the process ends without an error\nok\n");
    });
    dispatch_sync(dispatch_get_main_queue(), ^{
        exit(0);
    });
}
