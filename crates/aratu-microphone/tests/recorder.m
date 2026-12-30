// Tests the note of the `services` example from inside its process, beside its sea and a call. A simulator hears what the
// computer hears, so no microphone is opened here: a recorder of silence stands in the place of the one of the system.
#import <AVFoundation/AVFoundation.h>
#import <objc/runtime.h>

#import "../../aratu-metal/tests/rows_test.h"

@interface SilentRecorder : NSObject
@property (nonatomic, getter=isMeteringEnabled) BOOL meteringEnabled;
@property (nonatomic, readonly, getter=isRecording) BOOL recording;
@property (nonatomic, readonly) NSTimeInterval currentTime;
- (void)pause;
@end

static SilentRecorder *recorder;
static AVPlayer *player;
static NSString *category;
static BOOL isActive;

@implementation SilentRecorder {
    NSURL *_url;
    NSDictionary *_settings;
    NSDate *_since;
    NSTimeInterval _before;
}

- (instancetype)initWithURL:(NSURL *)url
                   settings:(NSDictionary *)settings
                      error:(__unused NSError **)error {
    self = [super init];
    _url = url;
    _settings = settings;
    recorder = self;
    return self;
}

- (BOOL)record {
    _since = NSDate.date;
    return YES;
}

- (void)pause {
    _before = self.currentTime;
    _since = nil;
}

- (BOOL)isRecording {
    return _since != nil;
}

- (NSTimeInterval)currentTime {
    return _before + (_since ? -_since.timeIntervalSinceNow : 0);
}

- (void)updateMeters {
}

- (float)peakPowerForChannel:(__unused NSUInteger)channel {
    return -20;
}

- (void)stop {
    [self pause];
    AVAudioFile *file = [[AVAudioFile alloc] initForWriting:_url settings:_settings error:nil];
    AVAudioFrameCount count = (AVAudioFrameCount)(_before * file.processingFormat.sampleRate);
    AVAudioPCMBuffer *silence =
        [[AVAudioPCMBuffer alloc] initWithPCMFormat:file.processingFormat frameCapacity:count];
    silence.frameLength = count;
    [file writeFromBuffer:silence error:nil];
}

@end

static void replace(Class class, SEL name, id block) {
    Method method = class_getInstanceMethod(class, name);
    class_replaceMethod(class, name, imp_implementationWithBlock(block), method_getTypeEncoding(method));
}

__attribute__((constructor)) static void openNoMicrophone(void) {
    replace(object_getClass(AVAudioRecorder.class), @selector(alloc), ^id(__unused id class) {
        return [SilentRecorder alloc];
    });
    replace(object_getClass(AVCaptureDevice.class), @selector(authorizationStatusForMediaType:),
            ^AVAuthorizationStatus(__unused id class, __unused AVMediaType type) {
                return AVAuthorizationStatusAuthorized;
            });
    replace(object_getClass(AVCaptureDevice.class),
            @selector(requestAccessForMediaType:completionHandler:),
            ^(__unused id class, __unused AVMediaType type, void (^answer)(BOOL)) { answer(YES); });
    replace(AVAudioSession.class, @selector(setCategory:withOptions:error:),
            ^BOOL(__unused id session, NSString *name, __unused NSUInteger options,
                  __unused NSError **error) {
                category = name;
                return YES;
            });
    replace(AVAudioSession.class, @selector(setActive:withOptions:error:),
            ^BOOL(__unused id session, BOOL active, __unused NSUInteger options,
                  __unused NSError **error) {
                isActive = active;
                return YES;
            });
    Method play = class_getInstanceMethod(AVPlayer.class, @selector(setRate:));
    void (*playLoudly)(id, SEL, float) = (void (*)(id, SEL, float))method_getImplementation(play);
    replace(AVPlayer.class, @selector(setRate:), ^(AVPlayer *told, float rate) {
        told.volume = 0.0001f;
        player = told;
        playLoudly(told, @selector(setRate:), rate);
    });
}

// Many labels end with a time.
static UIAccessibilityElement *rowOf(NSString *title) {
    for (id element in elementsIn(aratuView())) {
        if ([[element accessibilityLabel] hasPrefix:title]) {
            return element;
        }
    }
    return nil;
}

static void tapRow(NSString *title) {
    waitUntil([@"there is the row: " stringByAppendingString:title], ^BOOL {
        return rowOf(title) != nil;
    });
    check([@"a tap: " stringByAppendingString:title], ^BOOL {
        return [rowOf(title) accessibilityActivate];
    });
}

static void tellOfCall(NSDictionary *what) {
    dispatch_sync(dispatch_get_main_queue(), ^{
        [NSNotificationCenter.defaultCenter
            postNotificationName:AVAudioSessionInterruptionNotification
                          object:AVAudioSession.sharedInstance
                        userInfo:what];
    });
}

static void testBesideTheSea(void) {
    tapRow(@"Play the sea");
    waitUntil(@"the sea is heard", ^BOOL {
        return player.rate == 1 && [category isEqual:AVAudioSessionCategoryPlayback];
    });
    tapRow(@"Record a note");
    waitUntil(@"the note is recorded, and the sea stands still", ^BOOL {
        return recorder.isRecording && player.rate == 0;
    });
    check(@"in the category for both", ^BOOL {
        return isActive && [category isEqual:AVAudioSessionCategoryPlayAndRecord];
    });
    waitUntil(@"the row counts its seconds", ^BOOL { return rowOf(@"Pause the note, 0:02") != nil; });
    tapRow(@"Play the sea");
    waitUntil(@"the user may play the sea all the same", ^BOOL { return player.rate == 1; });
    check(@"which ends no recording", ^BOOL {
        return recorder.isRecording && [category isEqual:AVAudioSessionCategoryPlayAndRecord];
    });
}

static void testCall(void) {
    NSString *kind = AVAudioSessionInterruptionTypeKey;
    [recorder pause];
    tellOfCall(@{kind : @(AVAudioSessionInterruptionTypeBegan)});
    waitUntil(@"a call silences both", ^BOOL {
        return player.rate == 0 && rowOf(@"Go on with the note, 0:0") != nil;
    });
    tellOfCall(@{
        kind : @(AVAudioSessionInterruptionTypeEnded),
        AVAudioSessionInterruptionOptionKey : @(AVAudioSessionInterruptionOptionShouldResume)
    });
    waitUntil(@"the sea goes on after it", ^BOOL { return player.rate == 1; });
    check(@"and the note does not", ^BOOL { return !recorder.isRecording; });
    tapRow(@"Go on with the note");
    waitUntil(@"until the user says so", ^BOOL {
        return recorder.isRecording && player.rate == 0;
    });
}

static void testHearing(void) {
    tapRow(@"Keep the note");
    waitUntil(@"the sea has its category again", ^BOOL {
        return !recorder.isRecording && player.rate == 1
            && [category isEqual:AVAudioSessionCategoryPlayback];
    });
    tapRow(@"Play the sea");
    waitUntil(@"the app gives the sound back once nothing is heard", ^BOOL {
        return !isActive && [category isEqual:AVAudioSessionCategoryAmbient];
    });
    AVPlayer *sea = player;
    tapRow(@"Hear the note");
    waitUntil(@"the note is heard", ^BOOL { return player != sea && player.rate == 1; });
    check(@"with all that was said", ^BOOL {
        return fabs(CMTimeGetSeconds(player.currentItem.duration) - recorder.currentTime) < 0.2;
    });
}

static void runTests(void) {
    waitUntil(@"the app is open", ^BOOL { return elementLabeled(@"Notify now") != nil; });
    reveal(@"Ring a bell");
    testBesideTheSea();
    testCall();
    testHearing();
}
