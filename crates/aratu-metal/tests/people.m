// Chooses contacts for the `services` example, and keeps a visit in the calendar. Both screens are of another process
// of the system, so this test answers in their place. Their frameworks are loaded by the app, and not by this test.
#import "rows_test.h"

#import <Contacts/Contacts.h>
#import <ContactsUI/ContactsUI.h>
#import <EventKitUI/EventKitUI.h>

static NSString *const ONE = @"Choose a contact, No permission is asked for";
static NSString *const SEVERAL = @"Choose the crew";
static NSString *const VISIT = @"Plan a visit, Tomorrow at nine";

static id shown(NSString *kind) {
    UIViewController *top = aratuView().window.rootViewController.presentedViewController;
    BOOL isThere = [top isKindOfClass:NSClassFromString(kind)] && !top.isBeingPresented;
    return isThere ? top : nil;
}

static void openScreen(NSString *row, NSString *kind) {
    reveal(row);
    check([row stringByAppendingString:@" is tapped"], ^BOOL {
        return [elementLabeled(row) accessibilityActivate];
    });
    waitUntil(@"a screen of the system opens", ^BOOL { return shown(kind) != nil; });
}

static CNContact *person(NSString *name, NSString *phone, NSString *email) {
    CNMutableContact *person = [NSClassFromString(@"CNMutableContact") new];
    Class labeled = NSClassFromString(@"CNLabeledValue");
    Class number = NSClassFromString(@"CNPhoneNumber");
    person.givenName = name;
    person.familyName = @"Reis";
    CNPhoneNumber *phoneNumber = [number phoneNumberWithStringValue:phone];
    person.phoneNumbers = @[ [labeled labeledValueWithLabel:nil value:phoneNumber] ];
    person.emailAddresses = @[ [labeled labeledValueWithLabel:nil value:email] ];
    return person;
}

static void answerPicker(void (^answer)(CNContactPickerViewController *)) {
    dispatch_sync(dispatch_get_main_queue(), ^{
        CNContactPickerViewController *picker = shown(@"CNContactPickerViewController");
        answer(picker);
        [picker dismissViewControllerAnimated:YES completion:nil];
    });
}

static void waitForMessage(NSString *what, NSString *message) {
    waitUntil(what, ^BOOL { return elementLabeled(message) != nil; });
    waitUntil(@"the screen of the system is gone", ^BOOL {
        return aratuView().window.rootViewController.presentedViewController == nil;
    });
}

static void chooseContacts(void) {
    CNContact *__block dana, *__block leo;
    openScreen(ONE, @"CNContactPickerViewController");
    answerPicker(^(CNContactPickerViewController *picker) {
        dana = person(@"Dana", @"+55 48 99999-0001", @"dana@example.com");
        leo = person(@"Leo", @"+55 48 99999-0002", @"leo@example.com");
        if ([picker.delegate respondsToSelector:@selector(contactPicker:didSelectContacts:)]) {
            fail(@"one contact is chosen, and not several");
        }
        [picker.delegate contactPicker:picker didSelectContact:dana];
    });
    waitForMessage(@"the app has what reaches them",
                   @"Dana Reis, +55 48 99999-0001, dana@example.com");
    openScreen(SEVERAL, @"CNContactPickerViewController");
    answerPicker(^(CNContactPickerViewController *picker) {
        [picker.delegate contactPicker:picker didSelectContacts:@[ dana, leo ]];
    });
    waitForMessage(@"or several of them", @"Dana Reis, Leo Reis");
    openScreen(ONE, @"CNContactPickerViewController");
    answerPicker(^(CNContactPickerViewController *picker) {
        [picker.delegate contactPickerDidCancel:picker];
    });
    waitUntil(@"and nobody from who leaves", ^BOOL { return elementLabeled(ONE) != nil; });
}

static BOOL isTomorrowAtNine(NSDate *date) {
    NSCalendar *calendar = NSCalendar.currentCalendar;
    NSInteger hour = [calendar component:NSCalendarUnitHour fromDate:date];
    return [calendar isDateInTomorrow:date] && hour == 9;
}

static void planVisit(EKEventEditViewAction action, NSString *message) {
    openScreen(VISIT, @"EKEventEditViewController");
    check(@"it has what the app says of the visit", ^BOOL {
        EKEvent *visit = [shown(@"EKEventEditViewController") event];
        return [visit.title isEqualToString:@"Visit to the harbor"]
            && [visit.location hasPrefix:@"Pier 3"] && [visit.notes isEqualToString:@"Bring the charts"]
            && isTomorrowAtNine(visit.startDate) && !visit.isAllDay
            && [visit.endDate timeIntervalSinceDate:visit.startDate] == 3600;
    });
    dispatch_sync(dispatch_get_main_queue(), ^{
        EKEventEditViewController *editor = shown(@"EKEventEditViewController");
        [editor.editViewDelegate eventEditViewController:editor didCompleteWithAction:action];
    });
    waitForMessage(@"the app hears of it", message);
}

static void runTests(void) {
    waitUntil(@"the app is open", ^BOOL { return elementLabeled(@"Notify now") != nil; });
    check(@"nothing of contacts is loaded yet", ^BOOL {
        return NSClassFromString(@"CNContactPickerViewController") == nil;
    });
    chooseContacts();
    planVisit(EKEventEditViewActionSaved, @"In your calendar");
    planVisit(EKEventEditViewActionCanceled, @"Not in your calendar");
}
