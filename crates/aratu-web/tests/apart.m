// Tests what an app needs of a page, with the `browser` example from inside its process: a page apart, which
// is private and stays within its site, errors of a server, forms, headers and words from a page.
#import "page_server.h"
#import "page_test.h"

static PageServer *server;

static BOOL isShown(NSString *label) {
    return elementLabeled(label) != nil;
}

static void waitForLabel(NSString *label) {
    waitUntil([@"the app shows " stringByAppendingString:label], ^BOOL { return isShown(label); });
}

static void visit(NSString *address) {
    tapAddress();
    dispatch_sync(dispatch_get_main_queue(), ^{
        UITextField *field = editorOfApp();
        UITextRange *all = [field textRangeFromPosition:field.beginningOfDocument
                                             toPosition:field.endOfDocument];
        [field replaceRange:all withText:address];
        [field.delegate textFieldShouldReturn:field];
    });
}

static void visitHarbor(NSString *known, NSString *found) {
    resultOf(@"document.title = 'before'; 0");
    visit(server.harbor);
    waitForResult(@"document.title", @"Harbor");
    waitForResult(@"known.textContent", known);
    waitForResult(@"found.textContent", found);
}

static void chooseInSheet(NSString *choice) {
    activate(@"More");
    waitForLabel(choice);
    activate(choice);
    waitUntil(@"the sheet closes", ^BOOL { return !isShown(@"Done"); });
}

static void testWords(void) {
    waitForLabel(@"Scroll to the end");
    activate(@"Scroll to the end");
    waitUntil(@"the way to the end goes at the end", ^BOOL { return !isShown(@"Scroll to the end"); });
    resultOf(@"scrollTo(0, 0); 0");
    waitUntil(@"the page is back at its top", ^BOOL { return !isShown(@"Scroll to the top"); });
    check(@"its end was seen", ^BOOL { return !isShown(@"Scroll to the end"); });
    dispatch_sync(dispatch_get_main_queue(), ^{ webView().scrollView.zoomScale = 1.5; });
    waitForResult(@"String(visualViewport.scale)", @"1.5");
    check(@"also if it is zoomed", ^BOOL { return !isShown(@"Scroll to the end"); });
    dispatch_sync(dispatch_get_main_queue(), ^{ webView().scrollView.zoomScale = 1; });
    resultOf(@"let book = document.forms[0]; book.elements[0].value = 'Heron';"
              "book.elements[1].click(); 0");
    waitForLabel(@"Heron signed the visitors' book");
    resultOf(@"location.href = 'mangrove:the-sea'; 0");
    waitForLabel(@"Stopped before mangrove:the-sea");
    waitForResult(@"document.title", @"The mangrove");
}

static void testPlaceInText(void) {
    resultOf(@"scrollTo(0, 0); 0");
    waitUntil(@"the page is back at its top", ^BOOL { return !isShown(@"Scroll to the top"); });
    visit(@"https://mangrove.example/#roots");
    waitForLabel(@"Scroll to the top");
    waitForResult(@"document.title + location.hash", @"The mangrove#roots");
}

static void testNextPage(void) {
    resultOf(@"scrollTo(0, document.body.scrollHeight); 0");
    waitForLabel(@"Scroll to the top");
    resultOf([NSString stringWithFormat:@"location.href = '%@/pier'; 0", server.harbor]);
    waitForResult(@"document.title", @"Pier");
    waitForLabel(@"Scroll to the end");
    resultOf(@"document.title = 'before'; location.reload(); 0");
    waitForResult(@"document.title", @"Pier");
    resultOf(@"scrollTo(0, 450); 0");
    waitForLabel(@"Scroll to the top");
}

static void testPlaceInPage(void) {
    NSString *quay = [server.harbor stringByAppendingString:@"/quay"];
    visit(quay);
    waitForResult(@"document.title", @"Quay");
    waitForLabel(@"Scroll to the end");
    visit([quay stringByAppendingString:@"#buoy"]);
    waitForLabel(@"Scroll to the top");
    check(@"a place in the page is no other page", ^BOOL { return isShown(@"Scroll to the end"); });
}

static void testShortPage(void) {
    NSString *shortPage = [server.harbor stringByAppendingString:@"/check"];
    visit(shortPage);
    waitUntil(@"all of a short page is in sight", ^BOOL { return !isShown(@"Scroll to the end"); });
    __block int seen = 0;
    for (int time = 0; time < 5; time++) {
        visit(shortPage);
        for (int look = 0; look < 300; look++) {
            dispatch_sync(dispatch_get_main_queue(), ^{ seen += isShown(@"Scroll to the end"); });
            usleep(1000);
        }
    }
    check(@"and it never had a way to its end", ^BOOL { return seen == 0; });
}

static void testRequests(void) {
    visit([server.harbor stringByAppendingString:@"/check card=7"]);
    waitForResult(@"document.title", @"There");
    check(@"a form is sent", ^BOOL { return [server isAsked:@"POST /check" with:@"\r\n\r\ncard=7"]; });
    visit([server.harbor stringByAppendingString:@"/fog"]);
    waitForLabel(@"The server answered with error 404");
    check(@"a header is sent", ^BOOL { return [server isAsked:@"GET /fog" with:@"DNT: 1"]; });
    visit([server.harbor stringByAppendingString:@"/leave"]);
    waitForResult(@"document.title", @"There");
    check(@"a header is for the site that is asked", ^BOOL {
        return [server isAsked:@"GET /leave" with:@"DNT: 1"] && ![server isAsked:@"GET /there" with:@"DNT: 1"];
    });
    visitHarbor(@"nobody", @"nothing");
    waitUntil(@"the error is gone", ^BOOL { return !isShown(@"The server answered with error 404"); });
    visitHarbor(@"visitor 1", @"a boat");
    waitUntil(@"all of a short page is seen", ^BOOL { return !isShown(@"Scroll to the end"); });
    resultOf(@"app.postMessage('Nobody'); 0");
    resultOf(@"1 + 1");
    check(@"only the home page speaks to the app", ^BOOL {
        return !isShown(@"Nobody signed the visitors' book");
    });
}

static void testWayBackToRefusedPage(void) {
    NSString *refused = @"The server answered with error 404";
    resultOf(@"location.href = '/fog'; 0");
    waitForLabel(refused);
    resultOf(@"location.href = '/check'; 0");
    waitUntil(@"the next page is fine", ^BOOL { return !isShown(refused); });
    activate(@"Back");
    waitForLabel(refused);
    visitHarbor(@"visitor 1", @"a boat");
}

static void testPrivatePage(void) {
    chooseInSheet(@"Open apart");
    waitForLabel(@"Apart");
    waitForResult(@"known.textContent", @"nobody");
    waitForResult(@"found.textContent", @"nothing");
    visitHarbor(@"visitor 2", @"a boat");
    dispatch_sync(dispatch_get_main_queue(), ^{ [webView() _killWebContentProcess]; });
    waitForResult(@"document.title", @"Harbor");
    waitForResult(@"known.textContent", @"visitor 2");
    chooseInSheet(@"Back to the usual page");
    waitForResult(@"document.title", @"The mangrove");
    visitHarbor(@"visitor 1", @"a boat");
    chooseInSheet(@"Open apart");
    waitForResult(@"known.textContent", @"nobody");
    waitForResult(@"found.textContent", @"nothing");
}

static void testRules(void) {
    check(@"a frame may be from elsewhere", ^BOOL {
        return [server isAsked:@"GET /frame" with:@"Host: localhost"];
    });
    NSString *form = @"let form = document.createElement('form'); form.method = 'post';"
                      "form.action = '%@'; document.body.append(form); form.submit(); 0";
    NSString *window = @"let link = document.createElement('a'); link.target = '_blank';"
                        "link.href = '%@'; link.click(); 0";
    NSString *there = [server.elsewhere stringByAppendingString:@"/there"];
    NSString *stopped = [@"Stopped before " stringByAppendingString:there];
    for (NSString *script in @[
             @"location.href = '/leave'; 0", [NSString stringWithFormat:window, there],
             [NSString stringWithFormat:form, there], [NSString stringWithFormat:form, @"/moved"],
         ]) {
        visitHarbor(@"visitor 3", @"a boat");
        waitUntil(@"nothing is told", ^BOOL { return !isShown(stopped); });
        [server forget];
        resultOf(script);
        waitForLabel(stopped);
        waitForResult(@"document.title", @"Harbor");
        check(@"nobody asked elsewhere", ^BOOL {
            return ![server isAsked:@"/there" with:@"Host: localhost"];
        });
    }
}

static void runTests(void) {
    server = [PageServer new];
    waitUntil(@"the page is loaded", ^BOOL {
        return [webView().title isEqualToString:@"The mangrove"] && !webView().isLoading;
    });
    testWords();
    testPlaceInText();
    testNextPage();
    testPlaceInPage();
    testShortPage();
    testRequests();
    testWayBackToRefusedPage();
    testPrivatePage();
    testRules();
}
