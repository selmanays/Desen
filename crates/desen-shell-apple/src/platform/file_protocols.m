// Anchor the real SDK file-provider protocol; never synthesize runtime metadata.
#import <TargetConditionals.h>
#if TARGET_OS_OSX
#import <AppKit/NSFilePromiseProvider.h>

Protocol *desen_file_promise_provider_protocol(void) {
    return @protocol(NSFilePromiseProviderDelegate);
}
#endif
