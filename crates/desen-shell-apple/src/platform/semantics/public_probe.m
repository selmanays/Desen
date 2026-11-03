// Test-support candidate only. Compile this SAME support on both the authentic
// base and current producer. It calls existing Apple public APIs, not DAX APIs.
// The base's nil/empty native view children is a real first-boundary assertion.
#import <Foundation/Foundation.h>
#import <TargetConditionals.h>
#if TARGET_OS_OSX
#import <AppKit/AppKit.h>
#define DAXProbeView NSView
#else
#import <UIKit/UIKit.h>
#define DAXProbeView UIView
#endif

id DAXProbeFind(DAXProbeView *view, NSString *expectedRuntimeID) {
    if (![NSThread isMainThread] || !view || !expectedRuntimeID) return nil;
#if TARGET_OS_OSX
    NSArray *roots = view.accessibilityChildren;
#else
    NSArray *roots = view.accessibilityElements;
#endif
    NSMutableArray *pending = [NSMutableArray arrayWithArray:roots ?: @[]];
    NSHashTable *visited = [NSHashTable hashTableWithOptions:NSPointerFunctionsObjectPointerPersonality];
    while (pending.count) {
        id element = pending.lastObject;
        [pending removeLastObject];
        if ([visited containsObject:element]) continue;
        [visited addObject:element];
        if ([element respondsToSelector:@selector(accessibilityIdentifier)]
            && [[element accessibilityIdentifier] isEqualToString:expectedRuntimeID]) return element;
#if TARGET_OS_OSX
        if ([element respondsToSelector:@selector(accessibilityChildren)]) {
            NSArray *children = [element accessibilityChildren];
            if (children) [pending addObjectsFromArray:children];
        }
#else
        if ([element respondsToSelector:@selector(accessibilityElements)]) {
            NSArray *children = [element accessibilityElements];
            if (children) [pending addObjectsFromArray:children];
        }
#endif
    }
    return nil;
}

BOOL DAXProbeLabel(DAXProbeView *view, NSString *runtimeID, NSString *expectedLabel) {
    id element = DAXProbeFind(view, runtimeID);
    return element && [[element accessibilityLabel] isEqualToString:expectedLabel];
}

BOOL DAXProbeActivate(DAXProbeView *view, NSString *runtimeID) {
    id element = DAXProbeFind(view, runtimeID);
#if TARGET_OS_OSX
    return element && [element accessibilityPerformPress];
#else
    return element && [element accessibilityActivate];
#endif
}

BOOL DAXProbeHasNoProtectedValue(DAXProbeView *view, NSString *runtimeID) {
    id element = DAXProbeFind(view, runtimeID);
    return element && [element accessibilityValue] == nil;
}

#if TARGET_OS_OSX
BOOL DAXProbeLegacyActivate(DAXProbeView *view, NSString *runtimeID) {
    id element = DAXProbeFind(view, runtimeID);
    if (!element) return NO;
    @try {
        if (![[element accessibilityActionNames] containsObject:NSAccessibilityPressAction]) return NO;
        [element accessibilityPerformAction:NSAccessibilityPressAction];
        return YES;
    } @catch (NSException *exception) {
        fprintf(stderr, "legacy accessibility threw %s: %s\n",
            exception.name.UTF8String, exception.reason.UTF8String);
        return NO;
    }
}
#endif

#if TARGET_OS_OSX
BOOL DAXProbeOnlyPress(DAXProbeView *view, NSString *runtimeID) {
    id element = DAXProbeFind(view, runtimeID);
    return element
        && [element isAccessibilitySelectorAllowed:@selector(accessibilityPerformPress)]
        && ![element isAccessibilitySelectorAllowed:@selector(accessibilityPerformIncrement)]
        && ![element isAccessibilitySelectorAllowed:@selector(accessibilityPerformDecrement)]
        && ![element isAccessibilitySelectorAllowed:@selector(accessibilityPerformCancel)];
}
#endif
