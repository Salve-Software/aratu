// Brings a film with the `services` example, and ends the app as a crash does once some of it is there. The app
// that is opened after that finds it whole.
#import "rows_test.h"

static NSString *const BRING = @"Bring a film from there";
static NSString *const FILM = @"local/films/trailer.mp4";
static NSString *const WHOLE_FILM = @"local/films/trailer.mp4, 3000 kB, tap to forget";
static NSString *const PLACE = @"Library/dev.aratu.services/films/trailer.mp4";
static NSString *const ADDRESS = @"http://localhost:8123/film";
static const int SOME_KILOBYTES = 500;

static UIView<UITextInput> *editor(void) {
    return (UIView<UITextInput> *)findView(aratuView(), ^BOOL(UIView *view) {
        return view.isFirstResponder && [view conformsToProtocol:@protocol(UITextInput)];
    });
}

static NSString *film(void) {
    for (id element in elementsIn(aratuView())) {
        if ([[element accessibilityLabel] hasPrefix:FILM]) {
            return [element accessibilityLabel];
        }
    }
    return nil;
}

static BOOL isFilmThere(void) {
    NSString *file = [NSHomeDirectory() stringByAppendingPathComponent:PLACE];
    return [NSFileManager.defaultManager fileExistsAtPath:file];
}

static void writeAddress(void) {
    tap(@"Address");
    waitUntil(@"the field takes letters", ^BOOL { return editor() != nil; });
    dispatch_sync(dispatch_get_main_queue(), ^{
        UIView<UITextInput> *field = editor();
        UITextRange *all = [field textRangeFromPosition:field.beginningOfDocument
                                             toPosition:field.endOfDocument];
        [field replaceRange:all withText:ADDRESS];
        [field resignFirstResponder];
    });
    waitUntil(@"the address is in the field", ^BOOL {
        return [[elementLabeled(@"Address") accessibilityValue] isEqualToString:ADDRESS];
    });
}

static void runTests(void) {
    waitUntil(@"the app is open", ^BOOL { return elementLabeled(@"Notify now") != nil; });
    if (!isFilmThere()) {
        reveal(BRING);
        writeAddress();
        tap(BRING);
        waitUntil(@"some of the film is there", ^BOOL {
            NSString *told = [film() substringFromIndex:FILM.length + 2];
            return [told hasSuffix:@"tap to stop"] && told.intValue > SOME_KILOBYTES;
        });
        printf("ok\n");
        _exit(0);
    }
    reveal(WHOLE_FILM);
    tap(WHOLE_FILM);
    waitUntil(@"it is forgotten", ^BOOL { return film() == nil; });
    waitUntil(@"and deleted", ^BOOL { return !isFilmThere(); });
}
