// Uses the `mail` example by what it exposes to VoiceOver alone, from inside its own process.
#import <UIKit/UIKit.h>

typedef UIAccessibilityElement Element;

static UIView *find(UIView *view, BOOL (^wanted)(UIView *)) {
    if (wanted(view)) {
        return view;
    }
    for (UIView *inside in view.subviews) {
        UIView *found = find(inside, wanted);
        if (found) {
            return found;
        }
    }
    return nil;
}

static UIView *surface(void) {
    for (UIScene *scene in UIApplication.sharedApplication.connectedScenes) {
        for (UIWindow *window in ((UIWindowScene *)scene).windows) {
            UIView *found = find(window, ^BOOL(UIView *view) {
                return [NSStringFromClass(view.class) isEqualToString:@"AratuView"];
            });
            if (found) {
                return found;
            }
        }
    }
    return nil;
}

static NSArray<Element *> *read_now(void) {
    return surface().accessibilityElements ?: @[];
}

static NSArray<Element *> *rows(void) {
    NSMutableArray *rows = [NSMutableArray array];
    for (Element *element in read_now()) {
        CGRect frame = element.accessibilityFrameInContainerSpace;
        if ((element.accessibilityTraits & UIAccessibilityTraitButton) && frame.size.width > 300) {
            [rows addObject:element];
        }
    }
    return rows;
}

static Element *named(NSString *label) {
    for (Element *element in read_now()) {
        if ([element.accessibilityLabel isEqualToString:label]) {
            return element;
        }
    }
    return nil;
}

static CGFloat height(Element *element) {
    return element.accessibilityFrameInContainerSpace.size.height;
}

static void fail(NSString *what) {
    printf("FAILED: %s\nOn the screen:\n", what.UTF8String);
    for (Element *element in read_now()) {
        printf("  %s '%s' %s\n", element.accessibilityLabel.UTF8String,
               element.accessibilityValue.UTF8String,
               NSStringFromCGRect(element.accessibilityFrameInContainerSpace).UTF8String);
    }
    exit(1);
}

static void check(NSString *what, BOOL (^holds)(void)) {
    dispatch_sync(dispatch_get_main_queue(), ^{
        if (!holds()) {
            fail([@"not so: " stringByAppendingString:what]);
        }
        printf("  %s\n", what.UTF8String);
    });
}

static void await(NSString *what, BOOL (^look)(void)) {
    __block BOOL found = NO;
    for (int tries = 0; tries < 160 && !found; tries++) {
        usleep(50000);
        dispatch_sync(dispatch_get_main_queue(), ^{
            found = look();
        });
    }
    dispatch_sync(dispatch_get_main_queue(), ^{
        if (!found) {
            fail([@"no sign of " stringByAppendingString:what]);
        }
        printf("  %s\n", what.UTF8String);
    });
}

static void use(void) {
    await(@"the title, read first and as a heading", ^BOOL {
        Element *first = read_now().firstObject;
        return [first.accessibilityLabel isEqualToString:@"Inbox"]
            && (first.accessibilityTraits & UIAccessibilityTraitHeader);
    });
    check(@"rows in order", ^BOOL {
        CGFloat foot = 0;
        for (Element *row in rows()) {
            CGRect frame = row.accessibilityFrameInContainerSpace;
            if (CGRectGetMinY(frame) < foot) {
                return NO;
            }
            foot = CGRectGetMaxY(frame);
        }
        return rows().count > 4;
    });

    __block NSString *start;
    __block Element *kept;
    __block NSString *label;
    check(@"nothing before the start, nor across", ^BOOL {
        start = rows().firstObject.accessibilityLabel;
        kept = rows()[rows().count - 2];
        label = kept.accessibilityLabel;
        return ![kept accessibilityScroll:UIAccessibilityScrollDirectionUp]
            && ![kept accessibilityScroll:UIAccessibilityScrollDirectionRight]
            && ![kept accessibilityScroll:UIAccessibilityScrollDirectionLeft];
    });
    check(@"a page is turned", ^BOOL {
        return [kept accessibilityScroll:UIAccessibilityScrollDirectionDown];
    });
    await(@"other rows, and the same element for one that stayed", ^BOOL {
        return !named(start) && named(label) == kept;
    });

    __block CGFloat whole;
    check(@"the last row is reached", ^BOOL {
        Element *last = rows().lastObject;
        label = last.accessibilityLabel;
        whole = height(rows()[2]);
        [last accessibilityElementDidBecomeFocused];
        return YES;
    });
    await(@"all of it", ^BOOL {
        return height(named(label)) == whole;
    });
    await(@"the start, a page back at a time", ^BOOL {
        return ![rows().firstObject accessibilityScroll:UIAccessibilityScrollDirectionPrevious]
            && named(start);
    });

    check(@"a row is activated", ^BOOL {
        return [named(start) accessibilityActivate];
    });
    await(@"the message", ^BOOL { return named(@"Reply") != nil; });
    check(@"the escape gesture is taken", ^BOOL {
        return [surface() accessibilityPerformEscape];
    });
    await(@"the list again", ^BOOL { return named(@"Inbox") && !named(@"Reply"); });

    check(@"the row again", ^BOOL { return [named(start) accessibilityActivate]; });
    await(@"the message again", ^BOOL { return named(@"Reply") != nil; });
    __block Element *words;
    check(@"what it says, read as text", ^BOOL {
        for (Element *element in read_now()) {
            if ([element.accessibilityLabel containsString:@"the engine stays out of the water"]) {
                words = element;
            }
        }
        return (words.accessibilityTraits & UIAccessibilityTraitStaticText) != 0;
    });
    check(@"which is activated", ^BOOL { return [words accessibilityActivate]; });
    await(@"no editor for it", ^BOOL {
        return !find(surface(), ^BOOL(UIView *view) { return view.isFirstResponder; });
    });
    check(@"the flag, a switch that is off", ^BOOL {
        Element *flag = named(@"Flag");
        return [flag.accessibilityValue isEqualToString:@"0"]
            && (flag.accessibilityTraits & UIAccessibilityTraitButton);
    });
    check(@"the flag is activated", ^BOOL { return [named(@"Flag") accessibilityActivate]; });
    await(@"the flag on", ^BOOL {
        return [named(@"Flag").accessibilityValue isEqualToString:@"1"];
    });
    check(@"the answer", ^BOOL { return [named(@"Reply") accessibilityActivate]; });
    await(@"a field", ^BOOL { return named(@"Your answer") != nil; });
    check(@"sending waits for an answer", ^BOOL {
        return (named(@"Send").accessibilityTraits & UIAccessibilityTraitNotEnabled) != 0;
    });
    check(@"the field is activated", ^BOOL {
        return [named(@"Your answer") accessibilityActivate];
    });
    await(@"what is typed as its value", ^BOOL {
        UIView *editor = find(surface(), ^BOOL(UIView *view) { return view.isFirstResponder; });
        NSString *value = named(@"Your answer").accessibilityValue;
        if (editor && value.length == 0) {
            [(id<UIKeyInput>)editor insertText:@"Chego às seis"];
        }
        return [value isEqualToString:@"Chego às seis"];
    });
    await(@"sending on", ^BOOL {
        return (named(@"Send").accessibilityTraits & UIAccessibilityTraitNotEnabled) == 0;
    });
    printf("ok\n");
    exit(0);
}

__attribute__((constructor)) static void begin(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_DEFAULT, 0), ^{ use(); });
}
