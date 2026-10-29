// Real SDK protocol references anchor their Objective-C image metadata.
// No protocol is synthesized and no conformance check is bypassed.
#import <Foundation/Foundation.h>

Protocol *desen_url_session_data_protocol(void) {
    return @protocol(NSURLSessionDataDelegate);
}
Protocol *desen_url_session_download_protocol(void) {
    return @protocol(NSURLSessionDownloadDelegate);
}
Protocol *desen_url_session_websocket_protocol(void) {
    return @protocol(NSURLSessionWebSocketDelegate);
}
