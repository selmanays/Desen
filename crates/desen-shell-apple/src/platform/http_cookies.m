// App-owner cookie storage. Foundation remains responsible for matching,
// parsing and expiry; Keychain I/O lives in the Rust host worker.
#import <Foundation/Foundation.h>

typedef void (*DesenCookieCallback)(void *);
@interface DesenPrivateCookieStorage : NSHTTPCookieStorage {
    NSHTTPCookieStorage *_backing;
    void *_context;
    DesenCookieCallback _changed;
    DesenCookieCallback _releaseContext;
}
- (id)initWithBacking:(NSHTTPCookieStorage *)backing context:(void *)context
             changed:(DesenCookieCallback)changed release:(DesenCookieCallback)release;
@end
@implementation DesenPrivateCookieStorage
- (id)initWithBacking:(NSHTTPCookieStorage *)backing context:(void *)context
             changed:(DesenCookieCallback)changed release:(DesenCookieCallback)release {
    self = [super init];
    if (self) {
        _backing = [backing retain];
        _context = context;
        _changed = changed;
        _releaseContext = release;
    }
    return self;
}
- (NSArray *)cookies { return [_backing cookies]; }
- (NSArray *)cookiesForURL:(NSURL *)url { return [_backing cookiesForURL:url]; }
- (NSArray *)sortedCookiesUsingDescriptors:(NSArray *)descriptors {
    return [_backing sortedCookiesUsingDescriptors:descriptors];
}
- (NSHTTPCookieAcceptPolicy)cookieAcceptPolicy { return [_backing cookieAcceptPolicy]; }
- (void)setCookieAcceptPolicy:(NSHTTPCookieAcceptPolicy)policy { [_backing setCookieAcceptPolicy:policy]; }
- (void)setCookie:(NSHTTPCookie *)cookie {
    [_backing setCookie:cookie];
    _changed(_context);
}
- (void)deleteCookie:(NSHTTPCookie *)cookie {
    [_backing deleteCookie:cookie];
    _changed(_context);
}
- (void)removeCookiesSinceDate:(NSDate *)date {
    [_backing removeCookiesSinceDate:date];
    _changed(_context);
}
- (void)setCookies:(NSArray *)cookies forURL:(NSURL *)url mainDocumentURL:(NSURL *)main {
    [_backing setCookies:cookies forURL:url mainDocumentURL:main];
    _changed(_context);
}
// Foundation prefers the task-specific methods; intercepting only legacy
// setters or relying on undocumented notification object identity is unsafe.
- (void)storeCookies:(NSArray *)cookies forTask:(NSURLSessionTask *)task {
    [_backing storeCookies:cookies forTask:task];
    _changed(_context);
}
- (void)getCookiesForTask:(NSURLSessionTask *)task completionHandler:(void (^)(NSArray *))completion {
    [_backing getCookiesForTask:task completionHandler:completion];
}
- (void)dealloc {
    [_backing release];
    if (_releaseContext) { _releaseContext(_context); }
    [super dealloc];
}
@end

id desen_cookie_storage_new(id backing, void *context, DesenCookieCallback changed, DesenCookieCallback release) {
    return [[DesenPrivateCookieStorage alloc] initWithBacking:backing context:context changed:changed release:release];
}

static BOOL persistentCookie(NSHTTPCookie *cookie, NSDate *now) {
    // Discard is independent of Expires. A session cookie with an expiry
    // must still never enter a durable image.
    NSDate *expiry = [cookie expiresDate];
    return ![cookie isSessionOnly] && (!expiry || [expiry compare:now] == NSOrderedDescending);
}
id desen_cookie_snapshot(NSHTTPCookieStorage *storage) {
    @try {
        NSMutableArray *properties = [NSMutableArray array];
        NSDate *now = [NSDate date];
        for (NSHTTPCookie *cookie in [storage cookies]) {
            if (persistentCookie(cookie, now)) {
                NSDictionary *item = [cookie properties];
                if (!item) { return nil; }
                [properties addObject:item];
            }
        }
        // Properties may include NSDate and NSURL. Reducing them to a
        // guessed JSON subset loses real Foundation cookie semantics.
        NSError *error = nil;
        NSData *data = [NSKeyedArchiver archivedDataWithRootObject:properties requiringSecureCoding:YES error:&error];
        return error ? nil : [data retain];
    } @catch (NSException *exception) {
        // Never include exception/userInfo/cookie contents in diagnostics.
        return nil;
    }
}
int desen_cookie_restore(NSHTTPCookieStorage *storage, const unsigned char *bytes, size_t length) {
    @try {
        NSData *data = [NSData dataWithBytes:bytes length:length];
        NSSet *classes = [NSSet setWithObjects:[NSArray class], [NSDictionary class], [NSString class],
            [NSNumber class], [NSDate class], [NSURL class], [NSData class], nil];
        NSError *error = nil;
        id decoded = [NSKeyedUnarchiver unarchivedObjectOfClasses:classes fromData:data error:&error];
        if (error || ![decoded isKindOfClass:[NSArray class]]) { return 0; }
        NSMutableArray *accepted = [NSMutableArray array];
        NSDate *now = [NSDate date];
        for (id properties in decoded) {
            if (![properties isKindOfClass:[NSDictionary class]]) { return 0; }
            NSHTTPCookie *cookie = [NSHTTPCookie cookieWithProperties:properties];
            if (!cookie) { return 0; }
            if (persistentCookie(cookie, now)) { [accepted addObject:cookie]; }
        }
        // Validate the complete image first: an invalid tail cannot install
        // a prefix and then masquerade as successful cold restoration.
        for (NSHTTPCookie *cookie in accepted) { [storage setCookie:cookie]; }
        return 1;
    } @catch (NSException *exception) { return 0; }
}
