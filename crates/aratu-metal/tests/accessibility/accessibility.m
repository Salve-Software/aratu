// Drives the `mail` example with its accessibility elements only, like VoiceOver.
#import "../app_test.h"

typedef UIAccessibilityElement Element;

static NSArray<Element *> *elements(void) {
    return elementsIn(aratuView());
}

static CGRect frameOf(Element *element) {
    return element.accessibilityFrame;
}

static BOOL hasTrait(Element *element, UIAccessibilityTraits trait) {
    return (element.accessibilityTraits & trait) != 0;
}

static NSArray<Element *> *rows(void) {
    NSMutableArray *rows = [NSMutableArray array];
    for (Element *element in elements()) {
        if (hasTrait(element, UIAccessibilityTraitButton) && frameOf(element).size.width > 300) {
            [rows addObject:element];
        }
    }
    return rows;
}

static UIScrollView *list(void) {
    for (id element in aratuView().accessibilityElements) {
        if ([element isKindOfClass:UIScrollView.class]) {
            return element;
        }
    }
    return nil;
}

static UIView *firstResponder(void) {
    return findView(aratuView(), ^BOOL(UIView *view) {
        return view.isFirstResponder;
    });
}

static void testList(void) {
    waitUntil(@"the first element is the title, a heading", ^BOOL {
        Element *first = elements().firstObject;
        return [first.accessibilityLabel isEqualToString:@"Inbox"]
            && hasTrait(first, UIAccessibilityTraitHeader);
    });
    check(@"the rows are in order", ^BOOL {
        CGFloat previousBottom = 0;
        for (Element *row in rows()) {
            if (CGRectGetMinY(frameOf(row)) < previousBottom) {
                return NO;
            }
            previousBottom = CGRectGetMaxY(frameOf(row));
        }
        return rows().count > 4;
    });
    check(@"the list holds the rows, and says how many there are to see", ^BOOL {
        return [rows().firstObject accessibilityContainer] == list()
            && list().accessibilityElements.count == rows().count
            && list().accessibilityContainerType == UIAccessibilityContainerTypeList
            && list().contentSize.height > 50 * list().frame.size.height;
    });
    check(@"the rows below its edge are there to go on to", ^BOOL {
        return CGRectGetMinY(frameOf(rows().lastObject)) >= CGRectGetMaxY(list().frame);
    });
    check(@"a touch on the list is for the app", ^BOOL {
        CGRect row = frameOf(rows()[1]);
        CGPoint middle = CGPointMake(CGRectGetMidX(row), CGRectGetMidY(row));
        return [aratuView() hitTest:middle withEvent:nil] == aratuView();
    });
}

static NSString *testScrolling(void) {
    __block NSString *firstRow;
    __block Element *visibleRow;
    __block NSString *visibleLabel;
    check(@"the list only scrolls down from the start", ^BOOL {
        firstRow = rows().firstObject.accessibilityLabel;
        visibleRow = rows()[rows().count - 2];
        visibleLabel = visibleRow.accessibilityLabel;
        return ![visibleRow accessibilityScroll:UIAccessibilityScrollDirectionUp]
            && ![visibleRow accessibilityScroll:UIAccessibilityScrollDirectionRight]
            && ![visibleRow accessibilityScroll:UIAccessibilityScrollDirectionLeft];
    });
    check(@"the list scrolls by a page", ^BOOL {
        return [visibleRow accessibilityScroll:UIAccessibilityScrollDirectionDown];
    });
    waitUntil(@"the list says how far it is scrolled", ^BOOL {
        return list().contentOffset.y > 0.5 * list().frame.size.height;
    });
    waitUntil(@"a row that is still visible keeps its element", ^BOOL {
        return !elementLabeled(firstRow) && elementLabeled(visibleLabel) == visibleRow;
    });

    __block NSString *lastLabel;
    __block CGFloat rowHeight;
    check(@"the last row gets the focus", ^BOOL {
        Element *last = rows().lastObject;
        lastLabel = last.accessibilityLabel;
        rowHeight = frameOf(last).size.height;
        [last accessibilityElementDidBecomeFocused];
        return YES;
    });
    waitUntil(@"the focused row is fully visible", ^BOOL {
        CGRect row = frameOf(elementLabeled(lastLabel));
        return row.size.height == rowHeight && CGRectContainsRect(list().frame, row);
    });
    waitUntil(@"the list scrolls back to the start", ^BOOL {
        return ![rows().firstObject accessibilityScroll:UIAccessibilityScrollDirectionPrevious]
            && elementLabeled(firstRow);
    });
    check(@"the system scrolls the list", ^BOOL {
        [list() setContentOffset:CGPointMake(0, 10 * rowHeight) animated:YES];
        return YES;
    });
    waitUntil(@"other rows are there", ^BOOL {
        return !elementLabeled(firstRow) && list().contentOffset.y == 10 * rowHeight;
    });
    check(@"the system shows the start of the list", ^BOOL {
        [list() scrollRectToVisible:CGRectMake(0, 0, 10, 10) animated:NO];
        return YES;
    });
    waitUntil(@"the first row is there again", ^BOOL {
        return elementLabeled(firstRow) && list().contentOffset.y == 0;
    });
    return firstRow;
}

static void testNavigation(NSString *row) {
    check(@"a row is activated", ^BOOL { return [elementLabeled(row) accessibilityActivate]; });
    waitUntil(@"the message is open", ^BOOL { return elementLabeled(@"Reply") != nil; });
    check(@"the escape gesture is handled", ^BOOL {
        return [aratuView() accessibilityPerformEscape];
    });
    waitUntil(@"the list is back", ^BOOL {
        return elementLabeled(@"Inbox") && !elementLabeled(@"Reply");
    });
}

static void testMessage(NSString *row) {
    check(@"the row is activated again", ^BOOL {
        return [elementLabeled(row) accessibilityActivate];
    });
    waitUntil(@"the message is open again", ^BOOL { return elementLabeled(@"Reply") != nil; });
    __block Element *body;
    check(@"the message is static text", ^BOOL {
        for (Element *element in elements()) {
            if ([element.accessibilityLabel containsString:@"the engine stays out of the water"]) {
                body = element;
            }
        }
        return hasTrait(body, UIAccessibilityTraitStaticText);
    });
    check(@"the text can be activated", ^BOOL { return [body accessibilityActivate]; });
    waitUntil(@"the text did not open an editor", ^BOOL { return firstResponder() == nil; });
    check(@"the flag is a switch that is off", ^BOOL {
        Element *flag = elementLabeled(@"Flag");
        return [flag.accessibilityValue isEqualToString:@"0"]
            && hasTrait(flag, UIAccessibilityTraitButton);
    });
    check(@"the flag is activated", ^BOOL {
        return [elementLabeled(@"Flag") accessibilityActivate];
    });
    waitUntil(@"the flag is on", ^BOOL {
        return [elementLabeled(@"Flag").accessibilityValue isEqualToString:@"1"];
    });
}

static void testReply(void) {
    check(@"the reply opens", ^BOOL { return [elementLabeled(@"Reply") accessibilityActivate]; });
    waitUntil(@"the text field is there", ^BOOL { return elementLabeled(@"Your answer") != nil; });
    check(@"an empty reply cannot be sent", ^BOOL {
        return hasTrait(elementLabeled(@"Send"), UIAccessibilityTraitNotEnabled);
    });
    check(@"the text field is activated", ^BOOL {
        return [elementLabeled(@"Your answer") accessibilityActivate];
    });
    waitUntil(@"the typed text is the value of the field", ^BOOL {
        UIView *editor = firstResponder();
        NSString *value = elementLabeled(@"Your answer").accessibilityValue;
        if (editor && value.length == 0) {
            [(id<UIKeyInput>)editor insertText:@"Chego às seis"];
        }
        return [value isEqualToString:@"Chego às seis"];
    });
    waitUntil(@"the reply can be sent", ^BOOL {
        return !hasTrait(elementLabeled(@"Send"), UIAccessibilityTraitNotEnabled);
    });
}

static void runTests(void) {
    testList();
    NSString *row = testScrolling();
    testNavigation(row);
    testMessage(row);
    testReply();
}
