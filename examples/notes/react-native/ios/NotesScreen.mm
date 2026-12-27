#import "NotesScreen.h"

#import <Notes/Notes.h>
#import <React/RCTUtils.h>

@implementation NotesScreen

+ (NSString *)moduleName {
    return @"NotesScreen";
}

- (void)open:(NSDictionary *)value
     resolve:(RCTPromiseResolveBlock)resolve
      reject:(RCTPromiseRejectBlock)reject {
    dispatch_async(dispatch_get_main_queue(), ^{
        AratuViewController *notes = [[AratuViewController alloc] initWithValue:value];
        __weak AratuViewController *shown = notes;
        __block BOOL isDone = NO;
        void (^close)(id) = ^(id answer) {
            if (!isDone) {
                isDone = YES;
                resolve(answer);
                [shown dismissViewControllerAnimated:YES completion:nil];
            }
        };
        notes.onAnswer = close;
        notes.onClose = ^{
            close(nil);
        };
        notes.modalPresentationStyle = UIModalPresentationFullScreen;
        [RCTPresentedViewController() presentViewController:notes animated:YES completion:nil];
    });
}

- (std::shared_ptr<facebook::react::TurboModule>)getTurboModule:
    (const facebook::react::ObjCTurboModule::InitParams &)params {
    return std::make_shared<facebook::react::NativeNotesScreenSpecJSI>(params);
}

@end
