#import <AppKit/AppKit.h>
#import <ApplicationServices/ApplicationServices.h>
#import <AVFoundation/AVFoundation.h>
#import <ScreenCaptureKit/ScreenCaptureKit.h>
#import <Vision/Vision.h>
#include <stdbool.h>

// CGEvent / AX use points measured downwards from the main screen's top left.
// AppKit uses an upward Y axis. The conversion preserves negative monitor origins.
static NSPoint flipped(NSPoint p) {
    return NSMakePoint(p.x, NSMaxY(NSScreen.screens.firstObject.frame) - p.y);
}
static void (*emit)(int,int,int,int,int);
static CFMachPortRef tap;
static CFRunLoopSourceRef source;
static NSPanel *mask;
static bool consumed;
static NSPoint start;
static bool selecting;

@interface LDMask : NSView
@end
@implementation LDMask
- (BOOL)acceptsFirstMouse:(NSEvent *)event { return YES; }
- (void)mouseDown:(NSEvent *)e {
    start = NSEvent.mouseLocation;
    selecting = true;
    self.needsDisplay = YES;
}
- (void)mouseDragged:(NSEvent *)e { self.needsDisplay = YES; }
- (void)rightMouseDown:(NSEvent *)e { emit(0,0,0,0,0); }
- (void)mouseUp:(NSEvent *)e {
    if (!selecting) return;
    selecting = false;
    NSPoint a = flipped(start), b = flipped(NSEvent.mouseLocation);
    emit(fabs(a.x-b.x)>2 && fabs(a.y-b.y)>2 ? 2 : 0,a.x,a.y,b.x,b.y);
}
- (void)drawRect:(NSRect)dirty {
    [[NSColor colorWithWhite:0 alpha:0.3] setFill];
    NSRectFill(self.bounds);
    if (selecting) {
        NSPoint a = [mask convertPointFromScreen:start];
        NSPoint b = [mask convertPointFromScreen:NSEvent.mouseLocation];
        NSRect r = NSMakeRect(fmin(a.x,b.x), fmin(a.y,b.y), fabs(a.x-b.x), fabs(a.y-b.y));
        [[NSColor colorWithWhite:1 alpha:0.01] setFill];
        NSRectFillUsingOperation(r, NSCompositingOperationCopy);
        [NSColor.systemTealColor setStroke];
        NSFrameRect(r);
    }
}
@end
void ld_select(bool on) {
    [mask orderOut:nil];
    mask = nil;
    selecting = false;
    if (!on) return;
    NSRect total = NSScreen.screens.firstObject.frame;
    for (NSScreen *s in NSScreen.screens) total = NSUnionRect(total,s.frame);
    mask = [[NSPanel alloc] initWithContentRect:total
        styleMask:NSWindowStyleMaskBorderless | NSWindowStyleMaskNonactivatingPanel
        backing:NSBackingStoreBuffered defer:NO];
    mask.level = NSScreenSaverWindowLevel;
    mask.opaque = NO;
    mask.hidesOnDeactivate = NO;
    mask.backgroundColor = NSColor.clearColor;
    mask.contentView = [[LDMask alloc] initWithFrame:mask.contentView.bounds];
    [mask orderFrontRegardless];
}
void ld_set_floating(void *view, bool floating) {
    NSWindow *window = ((__bridge NSView *)view).window;
    window.hidesOnDeactivate = NO;
    window.level = floating ? NSFloatingWindowLevel : NSNormalWindowLevel;
}
void ld_card(void *view, int x, int y) {
    NSWindow *card = ((__bridge NSView *)view).window;
    if (!card) return;
    NSPoint p = flipped(NSMakePoint(x,y));
    for (NSScreen *screen in NSScreen.screens) {
        if (!NSPointInRect(p,screen.frame)) continue;
        NSRect r = screen.visibleFrame;
        NSSize s = card.frame.size;
        CGFloat left = p.x+14+s.width <= NSMaxX(r) ? p.x+14 : p.x-14-s.width;
        CGFloat top = p.y-14-s.height >= NSMinY(r) ? p.y-14 : p.y+14+s.height;
        [card setFrameTopLeftPoint:NSMakePoint(MAX(NSMinX(r),MIN(left,NSMaxX(r)-s.width)),
            MIN(NSMaxY(r),MAX(top,NSMinY(r)+s.height)))];
        break;
    }
    card.hidesOnDeactivate = NO;
    card.level = NSFloatingWindowLevel;
    [card orderFrontRegardless];
}
static CGEventRef clicked(CGEventTapProxy proxy, CGEventType type, CGEventRef e, void *data) {
    if (type==kCGEventTapDisabledByTimeout || type==kCGEventTapDisabledByUserInput) {
        consumed = false;
        return e;
    }
    if (type==kCGEventLeftMouseUp && consumed) {
        consumed = false;
        return NULL;
    }
    if (mask || type==kCGEventLeftMouseUp) return e;
    CGPoint p = CGEventGetLocation(e);
    if (type==kCGEventLeftMouseDown && (CGEventGetFlags(e)&kCGEventFlagMaskAlternate)) {
        NSInteger number = [NSWindow windowNumberAtPoint:flipped(p) belowWindowWithWindowNumber:0];
        if ([NSApp windowWithWindowNumber:number]) return e;
        consumed = true;
        emit(1,p.x,p.y,0,0);
        return NULL;
    }
    return e;
}
static bool enable(void) {
    if (!AXIsProcessTrusted()) return false;
    if (!tap) {
        CGEventMask events = CGEventMaskBit(kCGEventLeftMouseDown) |
            CGEventMaskBit(kCGEventLeftMouseUp);
        tap = CGEventTapCreate(kCGSessionEventTap,kCGHeadInsertEventTap,kCGEventTapOptionDefault,
                               events,clicked,NULL);
        if (!tap) return false;
        source = CFMachPortCreateRunLoopSource(NULL,tap,0);
        CFRunLoopAddSource(CFRunLoopGetMain(),source,kCFRunLoopCommonModes);
    }
    CGEventTapEnable(tap,true);
    return CGEventTapIsEnabled(tap);
}
void ld_watch(void (*send)(int,int,int,int,int)) { emit=send; enable(); }
bool ld_authorize(void) {
    if (enable()) return true;
    NSDictionary *options = @{(__bridge NSString *)kAXTrustedCheckOptionPrompt:@YES};
    AXIsProcessTrustedWithOptions((__bridge CFDictionaryRef)options);
    return false;
}
void ld_stop(void) {
    ld_select(false);
    if (source) {
        CFRunLoopRemoveSource(CFRunLoopGetMain(),source,kCFRunLoopCommonModes);
        CFRelease(source); source = NULL;
    }
    if (tap) { CFMachPortInvalidate(tap); CFRelease(tap); tap = NULL; }
}
int ld_selection_target(void) {
    return NSWorkspace.sharedWorkspace.frontmostApplication.processIdentifier;
}

char *ld_selected_text(int pid) {
    @autoreleasepool {
        if (pid <= 0 || !AXIsProcessTrusted() || ld_selection_target() != pid) return NULL;
        AXUIElementRef app = AXUIElementCreateApplication(pid);
        if (!app) return NULL;
        AXUIElementSetMessagingTimeout(app, 0.35);
        CFTypeRef focused = NULL, role = NULL, raw = NULL;
        AXUIElementCopyAttributeValue(app, kAXFocusedUIElementAttribute, &focused);
        CFRelease(app);
        if (!focused || CFGetTypeID(focused) != AXUIElementGetTypeID()) {
            if (focused) CFRelease(focused);
            return NULL;
        }
        AXUIElementRef element = (AXUIElementRef)focused;
        AXUIElementSetMessagingTimeout(element, 0.35);
        AXUIElementCopyAttributeValue(element, kAXSubroleAttribute, &role);
        if (!role || !CFEqual(role, CFSTR("AXSecureTextField"))) {
            AXUIElementCopyAttributeValue(element, kAXSelectedTextAttribute, &raw);
        }
        if (role) CFRelease(role);
        CFRelease(focused);
        if (!raw) return NULL;
        char *text = NULL;
        if (CFGetTypeID(raw) == CFStringGetTypeID() && ld_selection_target() == pid) {
            NSString *s = (__bridge NSString *)raw;
            const char *utf8 = s.length <= 10000 ? s.UTF8String : NULL;
            if (utf8) text = strdup(utf8);
        }
        CFRelease(raw);
        return text;
    }
}

char *ld_read(void) {
    NSString *s = [NSPasteboard.generalPasteboard stringForType:NSPasteboardTypeString];
    return s ? strdup(s.UTF8String) : NULL;
}
void ld_free(char *s) { free(s); }
bool ld_voice(const char *word, bool us) {
    @autoreleasepool {
        NSString *locale = us ? @"en-US" : @"en-GB";
        for (AVSpeechSynthesisVoice *v in AVSpeechSynthesisVoice.speechVoices) {
            if (![v.language isEqualToString:locale]) continue;
            if (word) {
                NSString *text = [NSString stringWithUTF8String:word];
                dispatch_async(dispatch_get_main_queue(), ^{
                    static AVSpeechSynthesizer *speaker;
                    if (!speaker) speaker = [AVSpeechSynthesizer new];
                    AVSpeechUtterance *u = [AVSpeechUtterance speechUtteranceWithString:text];
                    u.voice = v;
                    [speaker speakUtterance:u];
                });
            }
            return true;
        }
        return false;
    }
}

// Ask only for the character at the pointer, then a bounded range around it.
static NSString *direct(CGPoint point) {
    if (!AXIsProcessTrusted()) return nil;
    AXUIElementRef system = AXUIElementCreateSystemWide(), element = NULL;
    AXUIElementSetMessagingTimeout(system,0.10);
    AXUIElementCopyElementAtPosition(system,point.x,point.y,&element);
    CFRelease(system);
    if (!element) return nil;
    AXUIElementSetMessagingTimeout(element,0.10);
    AXValueRef pos = AXValueCreate(kAXValueCGPointType,&point);
    CFTypeRef raw = NULL;
    AXUIElementCopyParameterizedAttributeValue(element,kAXRangeForPositionParameterizedAttribute,pos,&raw);
    CFRelease(pos);
    CFRange range;
    NSString *result = nil;
    if (raw && CFGetTypeID(raw)==AXValueGetTypeID() && AXValueGetValue(raw,kAXValueCFRangeType,&range) && range.location>=0) {
        CFTypeRef bounds = NULL;
        CGRect r;
        AXUIElementCopyParameterizedAttributeValue(element,kAXBoundsForRangeParameterizedAttribute,raw,&bounds);
        if (bounds && CFGetTypeID(bounds)==AXValueGetTypeID() && AXValueGetValue(bounds,kAXValueCGRectType,&r) && CGRectContainsPoint(r,point)) {
            CFIndex n = 0;
            CFTypeRef length = NULL;
            AXUIElementCopyAttributeValue(element,kAXNumberOfCharactersAttribute,&length);
            if (length && CFGetTypeID(length)==CFNumberGetTypeID()) CFNumberGetValue(length,kCFNumberCFIndexType,&n);
            if (length) CFRelease(length);
            if (n>range.location) {
                CFIndex lo = MAX(0,range.location-80);
                CFRange local = CFRangeMake(lo,MIN(n-lo,161));
                AXValueRef v = AXValueCreate(kAXValueCFRangeType,&local);
                CFTypeRef value = NULL;
                AXUIElementCopyParameterizedAttributeValue(element,kAXStringForRangeParameterizedAttribute,v,&value);
                CFRelease(v);
                NSString *s = CFBridgingRelease(value);
                if ([s isKindOfClass:NSString.class]) {
                    NSRegularExpression *regex = [NSRegularExpression regularExpressionWithPattern:@"[A-Za-z]+(?:[-'’.][A-Za-z]+)*|[一-鿿]+" options:0 error:nil];
                    for (NSTextCheckingResult *m in [regex matchesInString:s options:0 range:NSMakeRange(0,s.length)])
                        if (NSLocationInRange(range.location-lo,m.range)) {result=[s substringWithRange:m.range];break;}
                }
            }
        }
        if (bounds) CFRelease(bounds);
    }
    if (raw) CFRelease(raw);
    CFRelease(element);
    return result;
}
static void recognize(CGImageRef image, CGRect crop, CGPoint point, bool pick, NSMutableArray *out) {
    VNRecognizeTextRequest *request = [VNRecognizeTextRequest new];
    request.recognitionLanguages = @[@"en-US",@"zh-Hans"];
    request.recognitionLevel = VNRequestTextRecognitionLevelAccurate;
    VNImageRequestHandler *handler = [[VNImageRequestHandler alloc] initWithCGImage:image options:@{}];
    if (![handler performRequests:@[request] error:nil]) return;
    for (VNRecognizedTextObservation *obs in request.results) {
        VNRecognizedText *text = [obs topCandidates:1].firstObject;
        if (!text.string.length) continue;
        CGRect box = obs.boundingBox;
        NSString *value = text.string;
        if (pick) {
            CGPoint normalized = CGPointMake((point.x-crop.origin.x)/crop.size.width,1-(point.y-crop.origin.y)/crop.size.height);
            if (!CGRectContainsPoint(box,normalized)) continue;
            NSRegularExpression *regex = [NSRegularExpression regularExpressionWithPattern:@"[A-Za-z]+(?:[-'’.][A-Za-z]+)*|[一-鿿]+" options:0 error:nil];
            value = nil;
            for (NSTextCheckingResult *m in [regex matchesInString:text.string options:0 range:NSMakeRange(0,text.string.length)]) {
                VNRectangleObservation *word = [text boundingBoxForRange:m.range error:nil];
                if (word && CGRectContainsPoint(word.boundingBox,normalized)) {value=[text.string substringWithRange:m.range];break;}
            }
            if (!value) continue;
        }
        [out addObject:@{@"text":value,@"y":@(round((crop.origin.y+(1-CGRectGetMaxY(box))*crop.size.height)/6)),
                         @"x":@(crop.origin.x+box.origin.x*crop.size.width)}];
    }
}
// The Rust caller runs on a worker. Never wait on the AppKit thread.
char *ld_recognize(int x,int y,int w,int h,bool pick) {
    @autoreleasepool {
        CGPoint point = CGPointMake(x,y);
        if (pick) {
            NSString *word = direct(point);
            if (word.length) return strdup(word.UTF8String);
        }
        if (w<1 || h<1 || (long long)w*h>16000000) return NULL;
        if (!CGPreflightScreenCaptureAccess()) {
            static dispatch_once_t once;
            dispatch_once(&once, ^{ CGRequestScreenCaptureAccess(); });
            if (!CGPreflightScreenCaptureAccess()) return NULL;
        }
        CGRect area = CGRectMake(pick?x-w/2:x,pick?y-h/2:y,w,h);
        dispatch_semaphore_t ready = dispatch_semaphore_create(0);
        __block SCShareableContent *content;
        [SCShareableContent getShareableContentExcludingDesktopWindows:YES onScreenWindowsOnly:YES
          completionHandler:^(SCShareableContent *c, NSError *err){content=c;dispatch_semaphore_signal(ready);}];
        if (dispatch_semaphore_wait(ready,dispatch_time(DISPATCH_TIME_NOW,5*NSEC_PER_SEC))) return NULL;
        NSMutableArray *out = [NSMutableArray array];
        for (SCDisplay *d in content.displays) {
            CGRect frame = CGDisplayBounds(d.displayID);
            CGRect clip = CGRectIntersection(area,frame);
            if (CGRectIsEmpty(clip)) continue;
            SCContentFilter *filter = [[SCContentFilter alloc] initWithDisplay:d excludingWindows:@[]];
            SCStreamConfiguration *config = [SCStreamConfiguration new];
            config.sourceRect = CGRectOffset(clip,-frame.origin.x,-frame.origin.y);
            config.width = ceil(clip.size.width*filter.pointPixelScale);
            config.height = ceil(clip.size.height*filter.pointPixelScale);
            if (config.width*config.height>16000000) return NULL;
            config.showsCursor = NO;
            config.capturesAudio = NO;
            dispatch_semaphore_t done = dispatch_semaphore_create(0);
            __block id pixels;
            [SCScreenshotManager captureImageWithFilter:filter configuration:config
              completionHandler:^(CGImageRef img,NSError *err){
                pixels=(__bridge id)img;dispatch_semaphore_signal(done);
            }];
            if (dispatch_semaphore_wait(done,dispatch_time(DISPATCH_TIME_NOW,5*NSEC_PER_SEC)) || !pixels) return NULL;
            recognize((__bridge CGImageRef)pixels,clip,point,pick,out);
            pixels = nil;
        }
        [out sortUsingDescriptors:@[[NSSortDescriptor sortDescriptorWithKey:@"y" ascending:YES],
                                    [NSSortDescriptor sortDescriptorWithKey:@"x" ascending:YES]]];
        NSString *s = [[out valueForKey:@"text"] componentsJoinedByString:@"\n"];
        return s.length ? strdup(s.UTF8String) : NULL;
    }
}
