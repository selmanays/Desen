// SDK-backed native semantics. Rust owns typed diff/token admission.
// This source requires -fobjc-arc for this file only; existing Apple bridge
// sources currently use manual reference counting and must keep their flags.
#import <Foundation/Foundation.h>
#import <TargetConditionals.h>
#import <dispatch/dispatch.h>
#include <math.h>
#import <Accessibility/AXCustomContent.h>
#import <objc/runtime.h>
#if TARGET_OS_OSX
#import <AppKit/AppKit.h>
#define DAXView NSView
#define DAXBase NSAccessibilityElement
#else
#import <UIKit/UIKit.h>
#define DAXView UIView
#define DAXBase UIAccessibilityElement
#endif

typedef BOOL (*DAXDispatch)(void *context, uint64_t token, id node,
                           id action, id custom);
@class DAXElement;

@interface DAXOwner : NSObject
@property(nonatomic, weak) DAXView *view;
@property(nonatomic) void *context;
@property(nonatomic) DAXDispatch dispatch;
@property(nonatomic) double density;
@property(nonatomic, strong) NSMutableDictionary<NSString *, DAXElement *> *elements;
@property(nonatomic, copy) NSArray<NSString *> *roots;
@property(nonatomic, copy) NSString *keyboardFocus;
@property(nonatomic, copy) NSString *inputTarget;
@property(nonatomic, strong) NSMutableDictionary *containers;
- (NSArray *)elementsForIDs:(NSArray<NSString *> *)ids;
@end

@interface DAXElement : DAXBase
@property(nonatomic, weak) DAXOwner *owner;
@property(nonatomic, copy) NSString *nodeID;
@property(nonatomic) uint64_t token;
@property(nonatomic) BOOL live;
// Immutable native projection of one complete SemanticsNode. Root supplies
// strings/arrays/maps directly from the typed Core payload, never Frame text.
@property(nonatomic, copy) NSDictionary *snapshot;
- (BOOL)perform:(NSString *)action custom:(NSString *)name;
@end


#if !TARGET_OS_OSX
@interface DAXContainer : NSObject
@property(nonatomic,weak) DAXOwner *owner;
@property(nonatomic,weak) DAXElement *node;
- (instancetype)initWithOwner:(DAXOwner *)owner node:(DAXElement *)node;
@end
@implementation DAXContainer
- (instancetype)initWithOwner:(DAXOwner *)owner node:(DAXElement *)node {if((self=[super init])){_owner=owner;_node=node;}return self;}
- (BOOL)isAccessibilityElement {return NO;}
- (UIAccessibilityContainerType)accessibilityContainerType {
    NSString *role=self.node.snapshot[@"role"];
    if([@[@"item-list",@"listbox",@"feed",@"tree"] containsObject:role])return UIAccessibilityContainerTypeList;
    if([@[@"region",@"navigation",@"main",@"banner",@"contentinfo",@"complementary",@"form",@"search"] containsObject:role])return UIAccessibilityContainerTypeLandmark;
    // No DataTable claim without the SDK's required table-cell protocol.
    return UIAccessibilityContainerTypeNone;
}
- (CGRect)accessibilityFrame {return self.node.accessibilityFrame;}
- (NSArray *)accessibilityElements {
    DAXElement *node=self.node;DAXOwner *owner=self.owner;
    if (!node.live||!owner.context||owner.elements[node.nodeID]!=node)return @[];
    NSMutableArray *elements=[NSMutableArray arrayWithObject:node];
    [elements addObjectsFromArray:[owner elementsForIDs:node.snapshot[@"children"]]];return elements;
}
- (NSInteger)accessibilityElementCount {return [self accessibilityElements].count;}
- (id)accessibilityElementAtIndex:(NSInteger)index {NSArray *a=[self accessibilityElements];return index>=0&&(NSUInteger)index<a.count?a[index]:nil;}
- (NSInteger)indexOfAccessibilityElement:(id)element {return [[self accessibilityElements] indexOfObjectIdenticalTo:element];}
- (id)accessibilityContainer {
    NSString *parent=self.node.snapshot[@"parent"];
    return parent?(self.owner.containers[parent]?:self.owner.view):self.owner.view;
}
@end
#endif

@implementation DAXOwner
- (instancetype)init {
    if ((self = [super init])) {
        _elements = [NSMutableDictionary dictionary]; _containers = [NSMutableDictionary dictionary]; _roots = @[];
    }
    return self;
}
- (NSArray *)elementsForIDs:(NSArray<NSString *> *)ids {
    NSMutableArray *out = [NSMutableArray arrayWithCapacity:ids.count];
    for (NSString *nodeID in ids) {
        DAXElement *element = self.elements[nodeID];
        if (element.live) {
#if TARGET_OS_OSX
            [out addObject:element];
#else
            if ([element.snapshot[@"children"] count]) {
                id container=self.containers[nodeID];
                if (!container) {container=[[DAXContainer alloc] initWithOwner:self node:element];self.containers[nodeID]=container;}
                [out addObject:container];
            } else [out addObject:element];
#endif
        }
    }
    return out;
}
@end

static NSString *DAXState(DAXElement *element, NSString *key) {
    return element.live ? element.snapshot[@"states"][key] : nil;
}

#if TARGET_OS_OSX
static NSNumber *DAXNumber(NSString *text){
    if(!text)return nil;
    NSScanner *scanner=[NSScanner scannerWithString:text];
    scanner.locale=[NSLocale localeWithLocaleIdentifier:@"en_US_POSIX"];
    double value;
    return [scanner scanDouble:&value]&&scanner.isAtEnd&&isfinite(value)?@(value):nil;
}

static NSAccessibilityRole DAXRole(NSString *role) {
    if ([role isEqualToString:@"heading"]) {
        if (@available(macOS 26.0, *)) return NSAccessibilityHeadingRole;
        return NSAccessibilityStaticTextRole;
    }
    // A semantics role conversion table, never an App/template/name test.
    static NSDictionary<NSString *, NSAccessibilityRole> *roles;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        roles = @{
            @"button":NSAccessibilityButtonRole,
            @"link":NSAccessibilityLinkRole,
            @"checkbox":NSAccessibilityCheckBoxRole,
            @"radio":NSAccessibilityRadioButtonRole,
            @"switch":NSAccessibilityCheckBoxRole,
            @"slider":NSAccessibilitySliderRole,
            @"spinbutton":NSAccessibilityIncrementorRole,
            @"textbox":NSAccessibilityTextFieldRole,
            @"searchbox":NSAccessibilityTextFieldRole,
            @"combobox":NSAccessibilityComboBoxRole,
            @"listbox":NSAccessibilityListRole,
            @"option":NSAccessibilityRowRole,
            @"item-list":NSAccessibilityListRole,
            @"listitem":NSAccessibilityRowRole,
            @"menu":NSAccessibilityMenuRole,
            @"menubar":NSAccessibilityMenuBarRole,
            @"menuitem":NSAccessibilityMenuItemRole,
            @"menuitemcheckbox":NSAccessibilityMenuItemRole,
            @"menuitemradio":NSAccessibilityMenuItemRole,
            @"tablist":NSAccessibilityTabGroupRole,
            @"tab":NSAccessibilityRadioButtonRole,
            @"tabpanel":NSAccessibilityGroupRole,
            @"toolbar":NSAccessibilityToolbarRole,
            @"tooltip":NSAccessibilityHelpTagRole,
            @"dialog":NSAccessibilityGroupRole,
            @"alertdialog":NSAccessibilityGroupRole,
            @"alert":NSAccessibilityGroupRole,
            @"status":NSAccessibilityGroupRole,
            @"log":NSAccessibilityGroupRole,
            @"timer":NSAccessibilityGroupRole,
            @"marquee":NSAccessibilityGroupRole,
            @"progressbar":NSAccessibilityProgressIndicatorRole,
            @"meter":NSAccessibilityLevelIndicatorRole,
            @"separator":NSAccessibilitySplitterRole,
            @"paragraph":NSAccessibilityStaticTextRole,
            @"img":NSAccessibilityImageRole,
            @"figure":NSAccessibilityGroupRole,
            @"table":NSAccessibilityTableRole,
            @"row":NSAccessibilityRowRole,
            @"rowgroup":NSAccessibilityGroupRole,
            @"cell":NSAccessibilityCellRole,
            @"columnheader":NSAccessibilityCellRole,
            @"rowheader":NSAccessibilityCellRole,
            @"grid":NSAccessibilityGridRole,
            @"gridcell":NSAccessibilityCellRole,
            @"tree":NSAccessibilityOutlineRole,
            @"treeitem":NSAccessibilityRowRole,
            @"treegrid":NSAccessibilityOutlineRole,
            @"group":NSAccessibilityGroupRole,
            @"radiogroup":NSAccessibilityRadioGroupRole,
            @"region":NSAccessibilityGroupRole,
            @"navigation":NSAccessibilityGroupRole,
            @"main":NSAccessibilityGroupRole,
            @"banner":NSAccessibilityGroupRole,
            @"contentinfo":NSAccessibilityGroupRole,
            @"complementary":NSAccessibilityGroupRole,
            @"form":NSAccessibilityGroupRole,
            @"search":NSAccessibilityGroupRole,
            @"article":NSAccessibilityGroupRole,
            @"document":NSAccessibilityGroupRole,
            @"feed":NSAccessibilityListRole,
            @"note":NSAccessibilityGroupRole,
            @"math":NSAccessibilityGroupRole,
            @"code":NSAccessibilityStaticTextRole,
            @"application":NSAccessibilityGroupRole,
            @"scrollbar":NSAccessibilityScrollBarRole,
            @"static-text":NSAccessibilityStaticTextRole
        };
    });
    return roles[role] ?: NSAccessibilityUnknownRole;
}
#endif

@implementation DAXElement
+ (void)initialize {
    if(self!=[DAXElement class])return;
    // The optional protocol has loaded-image lifetime. It is installed only
    // when the actual OS provides it; no newer framework is a load dependency.
    if(!NSProtocolFromString(@"AXCustomContentProvider"))[[NSBundle bundleWithPath:@"/System/Library/Frameworks/Accessibility.framework"] load];
    Protocol *protocol=NSProtocolFromString(@"AXCustomContentProvider");
    if(protocol)class_addProtocol(self,protocol);
}
// SDK setter is intentionally ignored: Core's typed immutable diff owns this
// derived property and no platform query may install a second source graph.
- (void)setAccessibilityCustomContent:(NSArray *)content {(void)content;}
- (BOOL)perform:(NSString *)action custom:(NSString *)name {
    DAXOwner *owner = self.owner;
    DAXView *view=owner.view;
    if (![NSThread isMainThread] || !view || !self.live || !owner.context || !owner.dispatch) return NO;
    if ([DAXState(self, @"disabled") isEqualToString:@"true"]) return NO;
    BOOL supported = [action isEqualToString:@"scroll-into-view"]
        || [self.snapshot[@"actions"] containsObject:action];
    if ([action isEqualToString:@"invoke"]) {
        supported = NO;
        for (NSDictionary *custom in self.snapshot[@"customActions"])
            if ([custom[@"name"] isEqualToString:name]) { supported = YES; break; }
    }
    if (!supported) return NO;
    // Root's Rust callback rechecks the live tree token before queueing.
    return owner.dispatch(owner.context,self.token,self.nodeID,action,name);
}
- (BOOL)isAccessibilityElement { return self.live && self.owner.context != NULL; }
- (NSString *)accessibilityIdentifier { return self.live ? self.nodeID : nil; }
- (NSString *)accessibilityLabel { return self.live ? self.snapshot[@"name"] : nil; }
- (id)accessibilityValue {
    if(!self.live||[self.snapshot[@"protected"] boolValue])return nil;
    NSString *value=self.snapshot[@"value"];
#if TARGET_OS_OSX
    NSNumber *number=DAXNumber(DAXState(self,@"value-now"));
    if(number)return number;
    if (!value) {
        NSString *checked=DAXState(self,@"checked")?:DAXState(self,@"pressed");
        if([checked isEqualToString:@"mixed"])return @2;
        if([checked isEqualToString:@"true"])return @1;
        if([checked isEqualToString:@"false"])return @0;
    }
#else
    if(!value)value=DAXState(self,@"value-now")?:DAXState(self,@"checked")?:DAXState(self,@"pressed");
#endif
    return value;
}
- (NSArray *)accessibilityElements {
#if TARGET_OS_OSX
    return [self.owner elementsForIDs:self.snapshot[@"children"]];
#else
    return nil; // DAXContainer carries traversal; this is the actual Core node.
#endif
}
- (NSArray *)accessibilityCustomContent {
    if(!self.live)return @[];
    Class content=NSClassFromString(@"AXCustomContent");
    if(!content){
        // Optional system framework; old deployment targets remain loadable.
        [[NSBundle bundleWithPath:@"/System/Library/Frameworks/Accessibility.framework"] load];
        content=NSClassFromString(@"AXCustomContent");
    }
    if(!content)return @[]; // SDK platform capability, never invented data.
    NSMutableArray *out=[NSMutableArray array];
    NSMutableDictionary *fields=[self.snapshot[@"states"] mutableCopy];
    fields[@"role"]=self.snapshot[@"role"];
    NSDictionary *live=self.snapshot[@"live"];
    if(live){fields[@"live"]=live[@"politeness"];fields[@"live-atomic"]=[live[@"atomic"] boolValue]?@"true":@"false";fields[@"live-busy"]=[live[@"busy"] boolValue]?@"true":@"false";}
    for(NSString *key in [[fields allKeys] sortedArrayUsingSelector:@selector(compare:)]){
        NSString *value=fields[key];if(!value.length)continue;
        [out addObject:[content customContentWithLabel:key value:value]];
    }
    NSDictionary *relations=self.snapshot[@"relations"];
    for(NSString *key in [[relations allKeys] sortedArrayUsingSelector:@selector(compare:)]){
        NSMutableArray *names=[NSMutableArray array];
        for(NSString *nodeID in relations[key]){
            DAXElement *target=self.owner.elements[nodeID];
            if(target.live&&[target.snapshot[@"name"] length])[names addObject:target.snapshot[@"name"]];
        }
        if(names.count)[out addObject:[content customContentWithLabel:key value:[names componentsJoinedByString:@", "]]];
    }
    return out;
}
- (NSArray *)accessibilityCustomActions {
    NSMutableArray *actions = [NSMutableArray array];
    __weak DAXElement *weakSelf = self;
    for (NSDictionary *custom in self.snapshot[@"customActions"]) {
        NSString *name = custom[@"name"], *label = custom[@"label"];
        if (!name || !label) continue;
#if TARGET_OS_OSX
        if (@available(macOS 10.13,*)) {
            [actions addObject:[[NSAccessibilityCustomAction alloc] initWithName:label handler:^BOOL {
                return [weakSelf perform:@"invoke" custom:name];
            }]];
        }
#else
        if (@available(iOS 13.0, *)) {
            [actions addObject:[[UIAccessibilityCustomAction alloc] initWithName:label actionHandler:^BOOL(UIAccessibilityCustomAction *unused) {
                return [weakSelf perform:@"invoke" custom:name];
            }]];
        }
#endif
    }
#if TARGET_OS_OSX
    // AppKit has no dedicated forward/backward scroll selector. Surface only
    // the real offered standard actions through its custom-action facility;
    // these dispatch standard Assist, never an invented authored Invoke name.
    if (@available(macOS 10.13,*)) {
        NSDictionary *labels=@{@"scroll-forward":@"Scroll forward",@"scroll-backward":@"Scroll backward"};
        for(NSString *action in @[@"scroll-forward",@"scroll-backward"])
            if([self.snapshot[@"actions"] containsObject:action])
                [actions addObject:[[NSAccessibilityCustomAction alloc] initWithName:labels[action] handler:^BOOL{
                    return [weakSelf perform:action custom:nil];
                }]];
    }
#endif
    return actions;
}

#if TARGET_OS_OSX
- (NSAccessibilityRole)accessibilityRole {return self.live?DAXRole(self.snapshot[@"role"]):nil;}
- (NSString *)accessibilityRoleDescription {return self.live?self.snapshot[@"role"]:nil;}
- (NSAccessibilitySubrole)accessibilitySubrole {
    if([self.snapshot[@"protected"] boolValue])return NSAccessibilitySecureTextFieldSubrole;
    NSString *r=self.snapshot[@"role"];
    if([r isEqualToString:@"searchbox"])return NSAccessibilitySearchFieldSubrole;
    if([r isEqualToString:@"switch"])return NSAccessibilitySwitchSubrole;
    if([r isEqualToString:@"tab"]){if(@available(macOS 10.13,*))return NSAccessibilityTabButtonSubrole;return nil;}
    if([r isEqualToString:@"treeitem"])return NSAccessibilityOutlineRowSubrole;
    if([r isEqualToString:@"row"])return NSAccessibilityTableRowSubrole;
    if([r isEqualToString:@"dialog"]||[r isEqualToString:@"alertdialog"])return NSAccessibilityDialogSubrole;
    return nil;
}
- (id)accessibilityMinValue {return DAXNumber(DAXState(self,@"value-min"));}
- (id)accessibilityMaxValue {return DAXNumber(DAXState(self,@"value-max"));}
- (NSString *)accessibilityValueDescription {return [self.snapshot[@"protected"] boolValue]?nil:self.snapshot[@"value"];}
- (NSAccessibilityOrientation)accessibilityOrientation {
    NSString *v=DAXState(self,@"orientation");return [v isEqualToString:@"horizontal"]?NSAccessibilityOrientationHorizontal:([v isEqualToString:@"vertical"]?NSAccessibilityOrientationVertical:NSAccessibilityOrientationUnknown);
}
- (NSInteger)accessibilityDisclosureLevel {return MAX(0,[DAXState(self,@"level") integerValue]-1);}
- (BOOL)isAccessibilitySelectorAllowed:(SEL)selector {
    NSString *action=nil;
    if(selector==@selector(accessibilityPerformPress))action=@"activate";
    else if(selector==@selector(accessibilityPerformIncrement))action=@"increment";
    else if(selector==@selector(accessibilityPerformDecrement))action=@"decrement";
    else if(selector==@selector(accessibilityPerformCancel))action=@"dismiss";
    else if(selector==@selector(setAccessibilityFocused:))action=@"focus";
    if(action)return self.isAccessibilityEnabled&&[self.snapshot[@"actions"] containsObject:action];
    if(selector==@selector(accessibilityDisclosureLevel))return DAXState(self,@"level")!=nil&&[self.snapshot[@"role"] isEqualToString:@"treeitem"];
    if(selector==@selector(accessibilityIndex))return DAXState(self,@"position")!=nil;
    return [super isAccessibilitySelectorAllowed:selector];
}
- (NSInteger)accessibilityIndex {NSString *v=DAXState(self,@"position");return v?[v integerValue]-1:NSNotFound;}
- (NSString *)accessibilityHelp { return self.live ? self.snapshot[@"description"] : nil; }
- (BOOL)isAccessibilityEnabled { return self.live && ![DAXState(self, @"disabled") isEqualToString:@"true"]; }
- (BOOL)isAccessibilitySelected { return [DAXState(self, @"selected") isEqualToString:@"true"]; }
- (BOOL)isAccessibilityExpanded { return [DAXState(self, @"expanded") isEqualToString:@"true"]; }
- (BOOL)isAccessibilityRequired { return [DAXState(self, @"required") isEqualToString:@"true"]; }
- (BOOL)isAccessibilityProtectedContent { return [self.snapshot[@"protected"] boolValue]; }
- (BOOL)isAccessibilityFocused { return self.live && [self.owner.keyboardFocus isEqualToString:self.nodeID]; }
- (void)setAccessibilityFocused:(BOOL)focused { if (focused) [self perform:@"focus" custom:nil]; }
- (id)accessibilityParent {
    NSString *parent = self.snapshot[@"parent"];
    return parent ? self.owner.elements[parent] : self.owner.view;
}
- (NSArray *)accessibilityChildren { return [self accessibilityElements]; }
- (NSArray *)accessibilityChildrenInNavigationOrder { return [self accessibilityChildren]; }
- (id)accessibilityTitleUIElement {
    NSArray *ids = [self.snapshot[@"nameFromRelation"] boolValue]?self.snapshot[@"relations"][@"labelled-by"]:nil;
    return ids.count==1?[[self.owner elementsForIDs:ids] firstObject]:nil;
}
- (NSArray *)accessibilityLinkedUIElements {
    return [self.owner elementsForIDs:self.snapshot[@"relations"][@"controls"]];
}
- (NSRect)accessibilityFrame {
    DAXView *view = self.owner.view;
    if (!self.live || !view.window) return NSZeroRect;
    double density = self.owner.density;
    if (!(density > 0.0) || !isfinite(density)) return NSZeroRect;
    NSRect device = [self.snapshot[@"bounds"] rectValue];
    NSRect local = NSMakeRect(NSMinX(view.bounds) + device.origin.x / density,
        NSMinY(view.bounds) + device.origin.y / density,
        device.size.width / density, device.size.height / density);
    if (!view.isFlipped)
        local.origin.y = NSMaxY(view.bounds) - device.origin.y / density - local.size.height;
    return [view.window convertRectToScreen:[view convertRect:local toView:nil]];
}
- (BOOL)accessibilityPerformPress { return [self perform:@"activate" custom:nil]; }
- (BOOL)accessibilityPerformIncrement { return [self perform:@"increment" custom:nil]; }
- (BOOL)accessibilityPerformDecrement { return [self perform:@"decrement" custom:nil]; }
- (BOOL)accessibilityPerformCancel { return [self perform:@"dismiss" custom:nil]; }
- (NSArray<NSAccessibilityActionName> *)accessibilityActionNames {
    NSMutableArray *names=[NSMutableArray array];
    if(!self.isAccessibilityEnabled)return names;
    NSDictionary *standard=@{@"activate":NSAccessibilityPressAction,@"increment":NSAccessibilityIncrementAction,@"decrement":NSAccessibilityDecrementAction,@"dismiss":NSAccessibilityCancelAction};
    for(NSString *action in self.snapshot[@"actions"]){
        NSString *name=standard[action];if(name)[names addObject:name];
    }
    if(@available(macOS 26.0,*))[names addObject:NSAccessibilityScrollToVisibleAction];
    return names;
}
- (void)accessibilityPerformAction:(NSAccessibilityActionName)action {
    if(@available(macOS 26.0,*))if([action isEqualToString:NSAccessibilityScrollToVisibleAction]){[self perform:@"scroll-into-view" custom:nil];return;}
    NSDictionary *standard=@{NSAccessibilityPressAction:@"activate",NSAccessibilityIncrementAction:@"increment",NSAccessibilityDecrementAction:@"decrement",NSAccessibilityCancelAction:@"dismiss"};
    NSString *operation=standard[action];if(operation)[self perform:operation custom:nil];
}
#else
- (NSString *)accessibilityHint { return self.live ? self.snapshot[@"description"] : nil; }
- (UIAccessibilityTraits)accessibilityTraits {
    UIAccessibilityTraits traits = UIAccessibilityTraitNone;
    NSString *role = self.snapshot[@"role"];
    if ([@[@"button", @"checkbox", @"switch", @"radio", @"tab"] containsObject:role]) traits |= UIAccessibilityTraitButton;
    if ([role isEqualToString:@"link"]) traits |= UIAccessibilityTraitLink;
    if ([role isEqualToString:@"searchbox"]) traits |= UIAccessibilityTraitSearchField;
    if([@[@"paragraph",@"heading",@"code"] containsObject:role])traits|=UIAccessibilityTraitStaticText;
    if ([@[@"alert",@"alertdialog"] containsObject:role])traits|=UIAccessibilityTraitSummaryElement;
    if ([@[@"status",@"log",@"timer",@"marquee"] containsObject:role])traits|=UIAccessibilityTraitUpdatesFrequently;
    if ([role isEqualToString:@"tablist"])traits|=UIAccessibilityTraitTabBar;
    if (@available(iOS 17.0,*))if([@[@"checkbox",@"switch",@"radio",@"menuitemcheckbox",@"menuitemradio"] containsObject:role])traits|=UIAccessibilityTraitToggleButton;
    if ([role isEqualToString:@"heading"]) traits |= UIAccessibilityTraitHeader;
    if ([role isEqualToString:@"img"]) traits |= UIAccessibilityTraitImage;
    if ([role isEqualToString:@"static-text"]) traits |= UIAccessibilityTraitStaticText;
    if ([@[@"slider", @"spinbutton"] containsObject:role]) traits |= UIAccessibilityTraitAdjustable;
    if ([DAXState(self, @"selected") isEqualToString:@"true"]) traits |= UIAccessibilityTraitSelected;
    if ([DAXState(self, @"disabled") isEqualToString:@"true"]) traits |= UIAccessibilityTraitNotEnabled;
    return traits;
}
- (CGRect)accessibilityFrame {
    DAXView *view = self.owner.view;
    if (!self.live || !view.window) return CGRectZero;
    double density = self.owner.density;
    if (!(density > 0.0) || !isfinite(density)) return CGRectZero;
    CGRect device = [self.snapshot[@"bounds"] CGRectValue];
    CGRect local = CGRectMake(CGRectGetMinX(view.bounds) + device.origin.x / density,
        CGRectGetMinY(view.bounds) + device.origin.y / density,
        device.size.width / density, device.size.height / density);
    return UIAccessibilityConvertFrameToScreenCoordinates(local, view);
}
- (BOOL)accessibilityActivate { return [self perform:@"activate" custom:nil]; }
- (void)accessibilityIncrement { [self perform:@"increment" custom:nil]; }
- (void)accessibilityDecrement { [self perform:@"decrement" custom:nil]; }
- (BOOL)accessibilityPerformEscape { return [self perform:@"dismiss" custom:nil]; }
- (BOOL)accessibilityScroll:(UIAccessibilityScrollDirection)direction {
    if (direction == UIAccessibilityScrollDirectionNext) return [self perform:@"scroll-forward" custom:nil];
    if (direction == UIAccessibilityScrollDirectionPrevious) return [self perform:@"scroll-backward" custom:nil];
    BOOL horizontal=[DAXState(self,@"orientation") isEqualToString:@"horizontal"];
    if(horizontal&&direction==UIAccessibilityScrollDirectionLeft)return [self perform:@"scroll-forward" custom:nil];
    if(horizontal&&direction==UIAccessibilityScrollDirectionRight)return [self perform:@"scroll-backward" custom:nil];
    if(!horizontal&&direction==UIAccessibilityScrollDirectionUp)return [self perform:@"scroll-forward" custom:nil];
    if(!horizontal&&direction==UIAccessibilityScrollDirectionDown)return [self perform:@"scroll-backward" custom:nil];
    return NO;
}
- (id)accessibilityContainer {
    DAXOwner *owner=self.owner;
    id own=owner.containers[self.nodeID];if(own)return own;
    NSString *parent=self.snapshot[@"parent"];
    return parent?(owner.containers[parent]?:owner.view):owner.view;
}
- (void)accessibilityElementDidBecomeFocused {
    DAXOwner *owner=self.owner;DAXView *view=owner.view;
    if(self.live&&view&&owner.context&&owner.dispatch){
        owner.dispatch(owner.context,self.token,self.nodeID,@"cursor-in",nil);
        [self perform:@"scroll-into-view" custom:nil];
    }
}
- (void)accessibilityElementDidLoseFocus {
    DAXOwner *owner=self.owner;DAXView *view=owner.view;
    if(self.live&&view&&owner.context&&owner.dispatch)owner.dispatch(owner.context,self.token,self.nodeID,@"cursor-out",nil);
}
- (NSString *)accessibilityLanguage {return DAXState(self,@"language");}
#endif
@end

// ARC bridge handles are retained until Root calls DAXClose then DAXRelease.
// An external AX client may retain an element longer: weak owner then becomes
// nil, and removed elements have already had their snapshots cleared.
void *DAXCreate(DAXView *view, void *context, DAXDispatch dispatch) {
    if (![NSThread isMainThread] || !view || !context || !dispatch) return NULL;
    DAXOwner *owner = [DAXOwner new];
    owner.view = view; owner.context = context; owner.dispatch = dispatch;
    return (__bridge_retained void *)owner;
}
void DAXUpsert(void *raw, NSString *nodeID, uint64_t token, NSDictionary *snapshot) {
    if (![NSThread isMainThread]) return;
    DAXOwner *owner = (__bridge DAXOwner *)raw;
    if (!owner.context) return;
    DAXElement *element = owner.elements[nodeID];
    if (element && element.token != token) { element.live = NO; element.snapshot = nil; [owner.containers removeObjectForKey:nodeID]; element = nil; }
    if (!element) {
#if TARGET_OS_OSX
        element = [DAXElement new];
#else
        element = [[DAXElement alloc] initWithAccessibilityContainer:owner.view];
#endif
        element.owner = owner; element.nodeID = nodeID; element.token = token;
        owner.elements[nodeID] = element;
    }
    element.snapshot = snapshot; element.live = YES;
    if(![snapshot[@"children"] count])[owner.containers removeObjectForKey:nodeID];
}
void DAXRemove(void *raw, NSString *nodeID) {
    if (![NSThread isMainThread]) return;
    DAXOwner *owner = (__bridge DAXOwner *)raw;
    DAXElement *element = owner.elements[nodeID];
    element.live = NO; element.snapshot = nil;
    [owner.elements removeObjectForKey:nodeID];
    [owner.containers removeObjectForKey:nodeID];
}
NSArray *DAXRoots(void *raw) {
    if (![NSThread isMainThread]) return @[];
    DAXOwner *owner = (__bridge DAXOwner *)raw;
    return owner.context ? [owner elementsForIDs:owner.roots] : @[];
}
void DAXSetRootsAndFocus(void *raw, NSArray<NSString *> *roots, NSString *focus) {
    if (![NSThread isMainThread]) return;
    DAXOwner *owner = (__bridge DAXOwner *)raw;
    owner.roots = roots; owner.keyboardFocus = focus;
}
void DAXSetDensity(void *raw, double density) {
    if (![NSThread isMainThread] || !(density > 0.0) || !isfinite(density)) return;
    DAXOwner *owner = (__bridge DAXOwner *)raw;
    if (owner.context) owner.density = density;
}
void DAXClose(void *raw) {
    if (![NSThread isMainThread]) return;
    DAXOwner *owner = (__bridge DAXOwner *)raw;
    owner.context = NULL; owner.dispatch = NULL;
    for (DAXElement *element in owner.elements.allValues) { element.live = NO; element.snapshot = nil; }
    [owner.elements removeAllObjects];[owner.containers removeAllObjects];owner.roots=@[];owner.keyboardFocus=nil;owner.inputTarget=nil;
}
void DAXRelease(void *raw) {
    if (![NSThread isMainThread] || !raw) return;
    DAXClose(raw);
    __unused DAXOwner *owner = (__bridge_transfer DAXOwner *)raw;
}

// Consume the actual ordered Core announcements; do not independently derive
// live text, busy/atomic behavior or repeat an announcement after a layout.
void DAXAnnounce(void *raw, NSString *text, BOOL assertive) {
    if (![NSThread isMainThread] || !text) return;
    DAXOwner *owner = (__bridge DAXOwner *)raw;
    if (!owner.context) return;
#if TARGET_OS_OSX
    NSAccessibilityPostNotificationWithUserInfo(owner.view, NSAccessibilityAnnouncementRequestedNotification,
        @{ NSAccessibilityAnnouncementKey: text,
           NSAccessibilityPriorityKey: @(assertive ? NSAccessibilityPriorityHigh : NSAccessibilityPriorityMedium) });
#else
    NSDictionary *attributes;
    if (@available(iOS 17.0, *)) {
        attributes = @{ UIAccessibilitySpeechAttributeAnnouncementPriority:
            assertive ? UIAccessibilityPriorityDefault : UIAccessibilityPriorityLow };
    } else {
        attributes = @{ UIAccessibilitySpeechAttributeQueueAnnouncement: @(!assertive) };
    }
    UIAccessibilityPostNotification(UIAccessibilityAnnouncementNotification,
        [[NSAttributedString alloc] initWithString:text attributes:attributes]);
#endif
}

void DAXSetInputTarget(void *raw,NSString *target){
    if(![NSThread isMainThread])return;DAXOwner *owner=(__bridge DAXOwner *)raw;
    if(owner.context)owner.inputTarget=target;
}
id DAXFocused(void *raw){
    if(![NSThread isMainThread])return nil;DAXOwner *owner=(__bridge DAXOwner *)raw;
    if(!owner.context||!owner.keyboardFocus)return nil;
    return owner.elements[owner.keyboardFocus];
}
void DAXNotify(void *raw,BOOL changed,BOOL focusChanged){
    if(![NSThread isMainThread])return;DAXOwner *owner=(__bridge DAXOwner *)raw;
    if(!owner.context||!owner.view)return;
#if TARGET_OS_OSX
    if(changed)NSAccessibilityPostNotification(owner.view,NSAccessibilityLayoutChangedNotification);
    id focused=DAXFocused(raw);
    if(focusChanged){id target=focused?:NSApp;if(target)NSAccessibilityPostNotification(target,NSAccessibilityFocusedUIElementChangedNotification);}
#else
    // nil reports layout change without selecting an invented VoiceOver cursor.
    if(changed)UIAccessibilityPostNotification(UIAccessibilityLayoutChangedNotification,nil);
#endif
}
