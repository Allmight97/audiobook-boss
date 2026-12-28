#import <AppKit/AppKit.h>
#import <objc/runtime.h>
#include <fcntl.h>
#include <string.h>
#include <unistd.h>
#include "abb_mac.h"

// Event bytes: kind, then little-endian x and y (points from the top left of the window's
// content) for drag events, then NUL-separated UTF-8 paths.
enum { OPENED = 1, DRAG_OVER = 2, DRAG_LEFT = 3, DROPPED = 4, FACTS = 5, QUIT = 6 };

static NSMutableArray<NSData *> *g_events;
static int g_pipe[2] = {-1, -1};

static void post(NSData *event) {
    const uint8_t *now = event.bytes;
    const uint8_t *last = g_events.lastObject.bytes;
    // The pointer reports many positions a second and only the newest one matters.
    if (last && now[0] == DRAG_OVER && last[0] == DRAG_OVER) {
        [g_events replaceObjectAtIndex:g_events.count - 1 withObject:event];
    } else {
        [g_events addObject:event];
    }
    uint8_t wake = 1;
    (void)!write(g_pipe[1], &wake, 1);
}

static NSMutableData *event_of(uint8_t kind) { return [NSMutableData dataWithBytes:&kind length:1]; }

static void add_point(NSMutableData *event, id<NSDraggingInfo> drag) {
    NSView *root = drag.draggingDestinationWindow.contentView;
    NSPoint p = [root convertPoint:drag.draggingLocation fromView:nil];
    float at[2] = {(float)p.x, (float)(root.isFlipped ? p.y : NSHeight(root.bounds) - p.y)};
    [event appendBytes:at length:sizeof at];
}

static void add_paths(NSMutableData *event, NSArray<NSURL *> *urls) {
    bool first = true;
    for (NSURL *url in urls) {
        const char *path = url.isFileURL ? url.fileSystemRepresentation : NULL;
        if (!path) continue;
        if (!first) [event appendBytes:"" length:1];
        [event appendBytes:path length:strlen(path)];
        first = false;
    }
}

static bool has_files(id<NSDraggingInfo> drag) {
    return [drag.draggingPasteboard canReadObjectForClasses:@[ NSURL.class ]
                                                    options:@{NSPasteboardURLReadingFileURLsOnlyKey : @YES}];
}

static NSDragOperation drag_over(id self, SEL cmd, id<NSDraggingInfo> drag) {
    (void)self;
    (void)cmd;
    if (!has_files(drag)) return NSDragOperationNone;
    NSMutableData *event = event_of(DRAG_OVER);
    add_point(event, drag);
    post(event);
    return NSDragOperationCopy;
}

static void drag_left(id self, SEL cmd, id<NSDraggingInfo> drag) {
    (void)self;
    (void)cmd;
    (void)drag;
    post(event_of(DRAG_LEFT));
}

static BOOL drag_dropped(id self, SEL cmd, id<NSDraggingInfo> drag) {
    (void)self;
    (void)cmd;
    NSArray<NSURL *> *urls =
        [drag.draggingPasteboard readObjectsForClasses:@[ NSURL.class ]
                                               options:@{NSPasteboardURLReadingFileURLsOnlyKey : @YES}];
    if (urls.count == 0) return NO;
    NSMutableData *event = event_of(DROPPED);
    add_point(event, drag);
    add_paths(event, urls);
    post(event);
    return YES;
}

static void open_urls(id self, SEL cmd, NSApplication *app, NSArray<NSURL *> *urls) {
    (void)self;
    (void)cmd;
    (void)app;
    NSMutableData *event = event_of(OPENED);
    add_paths(event, urls);
    if (event.length > 1) post(event);
}

@interface AbbFactsWatch : NSObject
@end
@implementation AbbFactsWatch
- (void)observeValueForKeyPath:(NSString *)path
                      ofObject:(id)object
                        change:(NSDictionary<NSKeyValueChangeKey, id> *)change
                       context:(void *)context {
    (void)path;
    (void)object;
    (void)change;
    (void)context;
    post(event_of(FACTS));
}
- (void)quitChosen:(id)sender {
    (void)sender;
    post(event_of(QUIT));
}
- (void)optionsChanged:(NSNotification *)note {
    (void)note;
    post(event_of(FACTS));
}
@end

static AbbFactsWatch *g_watch;

int32_t abb_mac_prepare(void) {
    if (g_pipe[0] >= 0) return g_pipe[0];
    // BloodUI installs this class as the app delegate and starts the app while opening its
    // window. The method must already be there, or files that launched the app are lost.
    Class delegate = NSClassFromString(@"UiAppDelegate");
    if (!delegate || !class_addMethod(delegate, @selector(application:openURLs:), (IMP)open_urls, "v@:@@")) return -1;
    if (pipe(g_pipe) != 0) return -1;
    for (int i = 0; i < 2; i++) {
        (void)fcntl(g_pipe[i], F_SETFD, FD_CLOEXEC);
        (void)fcntl(g_pipe[i], F_SETFL, O_NONBLOCK);
    }
    g_events = [NSMutableArray array];
    return g_pipe[0];
}

static bool attach_drops(void) {
    NSWindow *window = NSApp.windows.firstObject;
    Class delegate = [(NSObject *)window.delegate class];
    if (!delegate) return false;
    // AppKit passes a window's drag messages on to its delegate.
    bool added = class_addMethod(delegate, @selector(draggingEntered:), (IMP)drag_over, "Q@:@") &&
                 class_addMethod(delegate, @selector(draggingUpdated:), (IMP)drag_over, "Q@:@") &&
                 class_addMethod(delegate, @selector(draggingExited:), (IMP)drag_left, "v@:@") &&
                 class_addMethod(delegate, @selector(performDragOperation:), (IMP)drag_dropped, "B@:@");
    if (!added) return false;
    // AppKit may remember which methods a delegate had when it was set.
    id<NSWindowDelegate> same = window.delegate;
    window.delegate = nil;
    window.delegate = same;
    [window registerForDraggedTypes:@[ NSPasteboardTypeFileURL ]];
    return true;
}

// BloodUI draws under a clear title bar, which puts the window buttons over ABB's left panel.
static void plain_title_bar(NSString *title) {
    NSWindow *window = NSApp.windows.firstObject;
    if (!(window.styleMask & NSWindowStyleMaskFullSizeContentView)) return;
    NSSize content = window.contentView.frame.size;
    window.styleMask &= ~NSWindowStyleMaskFullSizeContentView;
    window.titlebarAppearsTransparent = NO;
    window.titleVisibility = NSWindowTitleVisible;
    window.title = title;
    [window setContentSize:content];
    [window center];
}

static bool attach_menu(NSString *name) {
    NSMenu *menu = NSApp.mainMenu.itemArray.firstObject.submenu;
    if (!menu) return false;
    [menu insertItemWithTitle:[@"About " stringByAppendingString:name]
                       action:@selector(orderFrontStandardAboutPanel:)
                keyEquivalent:@""
                      atIndex:0]
        .target = NSApp;
    [menu insertItem:NSMenuItem.separatorItem atIndex:1];
    NSMenuItem *services = [menu insertItemWithTitle:@"Services" action:nil keyEquivalent:@"" atIndex:2];
    services.submenu = [[NSMenu alloc] initWithTitle:@"Services"];
    NSApp.servicesMenu = services.submenu;
    [menu insertItem:NSMenuItem.separatorItem atIndex:3];
    // BloodUI reports Quit and the window's close button as the same event, and ABB asks for a
    // second press only for Quit.
    NSMenuItem *quit = menu.itemArray.lastObject;
    if (![quit.keyEquivalent isEqualToString:@"q"]) return false;
    quit.target = g_watch;
    quit.action = @selector(quitChosen:);
    return true;
}

uint32_t abb_mac_attach(const uint8_t *name, uint64_t name_len) {
    if (!NSApp || g_watch) return 0;
    NSString *title = [[NSString alloc] initWithBytes:name length:name_len encoding:NSUTF8StringEncoding];
    if (!title) return 0;
    g_watch = [AbbFactsWatch new];
    [NSApp addObserver:g_watch forKeyPath:@"effectiveAppearance" options:0 context:NULL];
    [NSWorkspace.sharedWorkspace.notificationCenter
        addObserver:g_watch
           selector:@selector(optionsChanged:)
               name:NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification
             object:nil];
    plain_title_bar(title);
    bool menu = attach_menu(title);
    bool drops = attach_drops();
    return menu && drops ? 1 : 0;
}

uint64_t abb_mac_take(uint8_t *out, uint64_t cap) {
    uint8_t drain[64];
    while (g_pipe[0] >= 0 && read(g_pipe[0], drain, sizeof drain) > 0) {
    }
    NSData *event = g_events.firstObject;
    if (!event) return 0;
    if (event.length <= cap) {
        memcpy(out, event.bytes, event.length);
        [g_events removeObjectAtIndex:0];
    }
    return event.length;
}

uint32_t abb_mac_facts(void) {
    NSAppearanceName best = [NSApp.effectiveAppearance
        bestMatchFromAppearancesWithNames:@[ NSAppearanceNameAqua, NSAppearanceNameDarkAqua ]];
    uint32_t dark = [best isEqualToString:NSAppearanceNameDarkAqua] ? 1u : 0u;
    uint32_t still = NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion ? 2u : 0u;
    return dark | still;
}

uint64_t abb_mac_screen(void) {
    NSSize size = NSScreen.mainScreen.visibleFrame.size;
    return (uint64_t)size.width << 32 | (uint32_t)size.height;
}

uint32_t abb_mac_open(const uint8_t *path, uint64_t path_len) {
    NSString *file = [[NSString alloc] initWithBytes:path length:path_len encoding:NSUTF8StringEncoding];
    return file && [NSWorkspace.sharedWorkspace openURL:[NSURL fileURLWithPath:file]];
}
