// The native media owner anchors the real installed SDK protocol metadata.
#import <AVFoundation/AVFoundation.h>

Protocol *desen_asset_resource_loader_protocol(void) {
    return @protocol(AVAssetResourceLoaderDelegate);
}
