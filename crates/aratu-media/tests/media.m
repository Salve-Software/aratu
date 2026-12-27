// Tests the sound and the film of the `services` example from inside its process: what the phone is
// told of them, a call, headphones that are pulled out, and what goes on out of sight.
#import <AVFoundation/AVFoundation.h>
#import <MediaPlayer/MediaPlayer.h>
#import <objc/runtime.h>

#import "../../aratu-metal/tests/rows_test.h"

@interface UIApplication (Home)
- (void)suspend;
@end

typedef void (*SetVolume)(id, SEL, float);

static NSMutableArray *players;
static NSMutableArray<AVAudioPlayer *> *bells;
static SetVolume setVolumeOfPlayer, setVolumeOfBell;

// Nobody near the Mac hears a test. What is quite silent would ask the phone for nothing.
static void whisper(id player, SEL name, float volume) {
    BOOL isBell = [player isKindOfClass:AVAudioPlayer.class];
    NSMutableArray *known = isBell ? bells : players;
    @synchronized(known) {
        if (![known containsObject:player]) {
            [known addObject:player];
        }
    }
    (isBell ? setVolumeOfBell : setVolumeOfPlayer)(player, name, volume * 0.0001f);
}

static SetVolume silence(Class class) {
    Method method = class_getInstanceMethod(class, @selector(setVolume:));
    return (SetVolume)method_setImplementation(method, (IMP)whisper);
}

__attribute__((constructor)) static void speakSoftly(void) {
    players = [NSMutableArray array];
    bells = [NSMutableArray array];
    setVolumeOfPlayer = silence(AVPlayer.class);
    setVolumeOfBell = silence(AVAudioPlayer.class);
}

static AVPlayer *playerWithFilm(BOOL hasFilm) {
    for (AVPlayer *player in [players copy]) {
        if (CGSizeEqualToSize(player.currentItem.presentationSize, CGSizeZero) != hasFilm) {
            return player;
        }
    }
    return nil;
}

static AVPlayer *sea(void) {
    return playerWithFilm(NO);
}

static AVPlayer *film(void) {
    return playerWithFilm(YES);
}

static double secondsOf(AVPlayer *player) {
    return CMTimeGetSeconds(player.currentTime);
}

static CALayer *layerOf(AVPlayer *player, CALayer *layer) {
    if ([layer isKindOfClass:AVPlayerLayer.class] && ((AVPlayerLayer *)layer).player == player) {
        return layer;
    }
    for (CALayer *child in layer.sublayers) {
        CALayer *found = layerOf(player, child);
        if (found) {
            return found;
        }
    }
    return nil;
}

static void tell(NSNotificationName name, NSDictionary *what) {
    dispatch_sync(dispatch_get_main_queue(), ^{
        [NSNotificationCenter.defaultCenter postNotificationName:name
                                                          object:AVAudioSession.sharedInstance
                                                        userInfo:what];
    });
}

static int countRinging(void) {
    int count = 0;
    @synchronized(bells) {
        for (AVAudioPlayer *bell in bells) {
            count += bell.isPlaying;
        }
    }
    return count;
}

static void testBell(void) {
    tap(@"Ring a bell");
    waitUntil(@"the bell rings", ^BOOL { return countRinging() == 1; });
    tap(@"Ring a bell");
    waitUntil(@"a second time while it is still heard", ^BOOL { return countRinging() == 2; });
    check(@"beside what other apps play", ^BOOL {
        return [AVAudioSession.sharedInstance.category isEqualToString:AVAudioSessionCategoryAmbient];
    });
}

// Its label ends with the seconds that were heard.
static void tapSea(void) {
    reveal(@"Ring a bell");
    check(@"the row of the sea can be tapped", ^BOOL {
        for (id element in elementsIn(aratuView())) {
            if ([[element accessibilityLabel] hasPrefix:@"Play the sea"]) {
                return [element accessibilityActivate];
            }
        }
        return NO;
    });
}

static void testSea(void) {
    tapSea();
    waitUntil(@"the sea is heard", ^BOOL { return sea().rate == 1 && secondsOf(sea()) > 1; });
    check(@"in the place of what other apps play", ^BOOL {
        return [AVAudioSession.sharedInstance.category
            isEqualToString:AVAudioSessionCategoryPlayback];
    });
    check(@"the lock screen has its title and its artist", ^BOOL {
        NSDictionary *shown = MPNowPlayingInfoCenter.defaultCenter.nowPlayingInfo;
        return [shown[MPMediaItemPropertyTitle] isEqual:@"The sea"]
            && [shown[MPMediaItemPropertyArtist] isEqual:@"Aratu Services"]
            && [shown[MPMediaItemPropertyPlaybackDuration] isEqual:@24];
    });
    check(@"and the buttons of one thing alone", ^BOOL {
        MPRemoteCommandCenter *buttons = MPRemoteCommandCenter.sharedCommandCenter;
        return buttons.playCommand.enabled && buttons.skipForwardCommand.enabled
            && buttons.changePlaybackPositionCommand.enabled && !buttons.nextTrackCommand.enabled;
    });
}

static void testCall(void) {
    NSNotificationName name = AVAudioSessionInterruptionNotification;
    NSString *kind = AVAudioSessionInterruptionTypeKey;
    tell(name, @{kind : @(AVAudioSessionInterruptionTypeBegan)});
    waitUntil(@"a call silences it", ^BOOL { return sea().rate == 0; });
    tell(name, @{
        kind : @(AVAudioSessionInterruptionTypeEnded),
        AVAudioSessionInterruptionOptionKey : @(AVAudioSessionInterruptionOptionShouldResume)
    });
    waitUntil(@"it goes on by itself after the call", ^BOOL { return sea().rate == 1; });
}

static void testHeadphones(void) {
    AVAudioSessionRouteChangeReason gone = AVAudioSessionRouteChangeReasonOldDeviceUnavailable;
    tell(AVAudioSessionRouteChangeNotification, @{AVAudioSessionRouteChangeReasonKey : @(gone)});
    waitUntil(@"it stops with the headphones", ^BOOL { return sea().rate == 0; });
    sleep(1);
    check(@"and stays so", ^BOOL { return sea().rate == 0; });
    tapSea();
    waitUntil(@"a tap plays it", ^BOOL { return sea().rate == 1; });
}

static void testFilm(void) {
    while (scroll(UIAccessibilityScrollDirectionDown)) {
    }
    waitUntil(@"the film moves", ^BOOL { return film().rate == 1 && secondsOf(film()) > 0.5; });
    check(@"with no sound", ^BOOL { return film().isMuted; });
    check(@"in a layer of the size of its box", ^BOOL {
        CALayer *layer = layerOf(film(), aratuView().window.layer);
        CGSize box = [elementLabeled(@"The tide") accessibilityFrame].size;
        return ((AVPlayerLayer *)layer).readyForDisplay
            && fabs(layer.bounds.size.width - box.width) < 1
            && fabs(layer.bounds.size.height - box.height) < 1;
    });
}

static void testOutOfSight(void) {
    check(@"the app is left", ^BOOL {
        [UIApplication.sharedApplication suspend];
        return YES;
    });
    waitUntil(@"nobody sees it", ^BOOL {
        return UIApplication.sharedApplication.applicationState == UIApplicationStateBackground;
    });
    __block double before = 0;
    dispatch_sync(dispatch_get_main_queue(), ^{ before = secondsOf(sea()); });
    sleep(4);
    check(@"the sea goes on", ^BOOL { return sea().rate == 1 && secondsOf(sea()) > before + 3; });
    check(@"the film does not", ^BOOL { return film().rate == 0; });
}

static void runTests(void) {
    waitUntil(@"the app is open", ^BOOL { return elementLabeled(@"Notify now") != nil; });
    testBell();
    testSea();
    testCall();
    testHeadphones();
    testFilm();
    testOutOfSight();
}
