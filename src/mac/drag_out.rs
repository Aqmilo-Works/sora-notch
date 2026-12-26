//! The macOS side of drag_out (drag_out.rs), its `os` module. Everything else there is shared.
//! A file is dragged out of the Tray with an AppKit drag session from the notch window's view (the file's own icon under
//! the pointer), started from the mouse event that is being handled, as drag-and-drop libraries do on the Mac.
#![allow(unused_imports, unused_unsafe)]
use super::*;
use std::cell::Cell;
use objc2::{define_class, msg_send, rc::Retained, runtime::ProtocolObject, AllocAnyThread, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSApplication, NSDragOperation, NSDraggingContext, NSDraggingItem, NSDraggingSession, NSDraggingSource, NSView, NSWindow, NSWorkspace};
use objc2_foundation::{NSArray, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, NSURL};

type Done = Box<dyn FnOnce(crate::AppResult<DragEnd>) + Send>;
struct Ivars { done: Cell<Option<Done>>, /** Sora's window (physical px: left, top, right, bottom). */ bounds: (i32, i32, i32, i32) }
define_class!(
    // The drag's source: copies only, and reports how the drag ended.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "SoraTrayDragSource"]
    #[ivars = Ivars]
    struct FileSource;

    unsafe impl NSObjectProtocol for FileSource {}

    unsafe impl NSDraggingSource for FileSource {
        #[unsafe(method(draggingSession:sourceOperationMaskForDraggingContext:))]
        fn operations(&self, _session: &NSDraggingSession, _context: NSDraggingContext) -> NSDragOperation { NSDragOperation::Copy }

        #[unsafe(method(draggingSession:endedAtPoint:operation:))]
        fn ended(&self, _session: &NSDraggingSession, _point: NSPoint, operation: NSDragOperation) {
            // Let go over Sora's own window, no other app has the files: the page decides what it means, as on Windows.
            let (l, t, r, b) = self.ivars().bounds;
            let at = crate::shell::cursor().filter(|(x, y)| *x >= l && *x < r && *y >= t && *y < b).map(|(x, y)| (x - l, y - t));
            if let Some(done) = self.ivars().done.take() { done(Ok(DragEnd { accepted: at.is_none() && operation != NSDragOperation::None, at })); }
        }
    }
);

pub(super) fn start_drag(paths: &[String], bounds: (i32, i32, i32, i32), window: &tauri::WebviewWindow, done: Done) {
    let Some(mtm) = MainThreadMarker::new() else { return done(Err("The drag must start on the main thread".into())) };
    let Ok(ns) = window.ns_window() else { return done(Err("The notch window is not ready".into())) };
    let ns: &NSWindow = unsafe { &*(ns as *const NSWindow) };
    let (Some(view), Some(event)) = (ns.contentView(), NSApplication::sharedApplication(mtm).currentEvent()) else { return done(Err("No mouse drag to start from".into())) };
    // Each file's icon, 48 points, under the pointer (several fan out a little).
    let at = view.convertPoint_fromView(event.locationInWindow(), None);
    let items: Vec<_> = paths.iter().enumerate().map(|(i, path)| {
        let url = NSURL::fileURLWithPath(&NSString::from_str(path));
        let item = NSDraggingItem::initWithPasteboardWriter(NSDraggingItem::alloc(), ProtocolObject::from_ref(&*url));
        let icon = NSWorkspace::sharedWorkspace().iconForFile(&NSString::from_str(path));
        let step = (i.min(4) * 4) as f64;
        unsafe { item.setDraggingFrame_contents(NSRect::new(NSPoint::new(at.x - 24.0 + step, at.y - 24.0 - step), NSSize::new(48.0, 48.0)), Some(&icon)) };
        item
    }).collect();
    let source = FileSource::alloc(mtm).set_ivars(Ivars { done: Cell::new(Some(done)), bounds });
    let source: Retained<FileSource> = unsafe { msg_send![super(source), init] };
    let items = NSArray::from_retained_slice(&items);
    let _session = view.beginDraggingSessionWithItems_event_source(&items, &event, ProtocolObject::from_ref(&*source));
    // The session holds its source weakly: keep it alive until the drag ends (it reports once, then is not used again).
    std::mem::forget(source);
}
