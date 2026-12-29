// The site of a harbor in the process of a test, and another site by the name localhost. It keeps what it
// was asked, and knows the visitors that it counted, and not one of an earlier test.
#import <Foundation/Foundation.h>
#import <netinet/in.h>
#import <sys/socket.h>

@interface PageServer : NSObject
@property(readonly) NSString *harbor;
@property(readonly) NSString *elsewhere;
@end

@implementation PageServer {
    int _listener;
    int _visitors;
    NSMutableArray<NSString *> *_asked;
}

- (instancetype)init {
    self = [super init];
    struct sockaddr_in address = {.sin_family = AF_INET,
                                  .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
    socklen_t length = sizeof address;
    _asked = [NSMutableArray array];
    _listener = socket(AF_INET, SOCK_STREAM, 0);
    bind(_listener, (struct sockaddr *)&address, length);
    listen(_listener, 16);
    getsockname(_listener, (struct sockaddr *)&address, &length);
    int port = ntohs(address.sin_port);
    _harbor = [NSString stringWithFormat:@"http://127.0.0.1:%d", port];
    _elsewhere = [NSString stringWithFormat:@"http://localhost:%d", port];
    [NSThread detachNewThreadWithBlock:^{ [self serve]; }];
    return self;
}

- (BOOL)isAsked:(NSString *)request with:(NSString *)part {
    @synchronized(self) {
        for (NSString *asked in _asked) {
            if ([asked containsString:request] && [asked containsString:part]) {
                return YES;
            }
        }
        return NO;
    }
}

- (void)forget {
    @synchronized(self) {
        [_asked removeAllObjects];
    }
}

- (void)serve {
    for (;;) {
        int client = accept(_listener, NULL, NULL);
        dispatch_async(dispatch_get_global_queue(QOS_CLASS_DEFAULT, 0), ^{
            NSString *request = [self readFrom:client];
            if (request.length > 0) {
                NSData *answer = [[self answerTo:request] dataUsingEncoding:NSUTF8StringEncoding];
                send(client, answer.bytes, answer.length, 0);
            }
            close(client);
        });
    }
}

- (NSString *)readFrom:(int)client {
    NSMutableData *read = [NSMutableData data];
    char part[4096];
    for (ssize_t count; (count = recv(client, part, sizeof part, 0)) > 0;) {
        [read appendBytes:part length:(NSUInteger)count];
        NSString *request = [[NSString alloc] initWithData:read encoding:NSUTF8StringEncoding];
        NSArray<NSString *> *head = [request componentsSeparatedByString:@"\r\n\r\n"];
        NSRange length = [request rangeOfString:@"Content-Length: "];
        BOOL hasBody = length.location != NSNotFound;
        NSInteger body = hasBody ? [request substringFromIndex:NSMaxRange(length)].integerValue : 0;
        if (head.count > 1 && (NSInteger)head[1].length >= body) {
            return request;
        }
    }
    return @"";
}

- (NSString *)answerTo:(NSString *)request {
    NSString *path = [request componentsSeparatedByString:@" "][1];
    NSString *away = [NSString stringWithFormat:@"Location: %@/there\r\n", _elsewhere];
    @synchronized(self) {
        [_asked addObject:request];
        if ([path isEqualToString:@"/"]) {
            return [self harborFor:request];
        }
    }
    if ([path isEqualToString:@"/leave"]) {
        return [self page:@"302 Found" headers:away body:@""];
    }
    if ([path isEqualToString:@"/moved"]) {
        return [self page:@"307 Moved" headers:away body:@""];
    }
    if ([@[ @"/there", @"/frame", @"/check" ] containsObject:path]) {
        return [self page:@"200 OK" headers:@"" body:@"<title>There</title>"];
    }
    if ([path isEqualToString:@"/pier"]) {
        return [self page:@"200 OK" headers:@"" body:
            @"<title>Pier</title><meta name=viewport content='width=device-width'>"
             "<p style='height: 1200px'>"];
    }
    if ([path isEqualToString:@"/quay"]) {
        return [self page:@"200 OK" headers:@"" body:
            @"<title>Quay</title><meta name=viewport content='width=device-width'>"
             "<p style='height: 600px'><p id=buoy style='height: 2000px'>"];
    }
    return [self page:@"404 Not Found" headers:@"" body:@"<title>Fog</title>"];
}

- (NSString *)harborFor:(NSString *)request {
    NSRange cookie = [request rangeOfString:@"Cookie: visitor="];
    BOOL hasCookie = cookie.location != NSNotFound;
    int number = hasCookie ? [request substringFromIndex:NSMaxRange(cookie)].intValue : 0;
    BOOL isKnown = number > 0 && number <= _visitors;
    NSString *visitor = isKnown ? [NSString stringWithFormat:@"visitor %d", number] : @"nobody";
    NSString *new = @"";
    if (!isKnown) {
        new = [NSString stringWithFormat:@"Set-Cookie: visitor=%d; Max-Age=600\r\n", ++_visitors];
    }
    NSString *body = [NSString stringWithFormat:
        @"<title>Harbor</title><p id=known>%@</p><p id=found></p>"
         "<script>found.textContent = localStorage.boat || 'nothing'; localStorage.boat = 'a boat'"
         "</script><iframe src='%@/frame'></iframe>", visitor, _elsewhere];
    return [self page:@"200 OK" headers:new body:body];
}

- (NSString *)page:(NSString *)status headers:(NSString *)headers body:(NSString *)body {
    return [NSString stringWithFormat:@"HTTP/1.1 %@\r\nContent-Type: text/html; charset=utf-8\r\n%@"
                                       "Content-Length: %lu\r\nConnection: close\r\n\r\n%@",
                                      status, headers, (unsigned long)body.length, body];
}

@end
