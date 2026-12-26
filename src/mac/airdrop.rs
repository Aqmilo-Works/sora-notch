//! AirDrop, only on a Mac: macOS's own service with its own window, which shows who is nearby and sends. Sora hands it the
//! files picked in Send and hears how it ended. Files others send over AirDrop arrive in Downloads, by macOS itself.
use std::cell::{Cell, RefCell};
use objc2::{define_class, msg_send, rc::Retained, runtime::{AnyObject, ProtocolObject}, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSApplication, NSSharingService, NSSharingServiceDelegate, NSSharingServiceNameSendViaAirDrop};
use objc2_foundation::{NSArray, NSError, NSObject, NSObjectProtocol, NSString, NSURL};
use serde_json::json;
use tauri::{Emitter, Manager};
use crate::AppResult;

/// NSUserCancelledError: the window was closed without sending.
const CANCELLED: isize = 3072;
struct Batch { app: tauri::AppHandle, paths: Vec<String>, over: Cell<bool> }
define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "SoraAirDrop"]
    #[ivars = Batch]
    struct Ending;
    unsafe impl NSObjectProtocol for Ending {}
    unsafe impl NSSharingServiceDelegate for Ending {
        #[unsafe(method(sharingService:didShareItems:))]
        fn shared(&self, _: &NSSharingService, _: &NSArray) { self.tell(true, None); }
        #[unsafe(method(sharingService:didFailToShareItems:error:))]
        fn failed(&self, _: &NSSharingService, _: &NSArray, error: &NSError) {
            self.tell(false, (error.code() != CANCELLED).then(|| error.localizedDescription().to_string()));
        }
    }
);
impl Ending {
    fn new(mtm: MainThreadMarker, batch: Batch) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(batch);
        unsafe { msg_send![super(this), init] }
    }
    fn tell(&self, sent: bool, error: Option<String>) {
        let b = self.ivars();
        b.over.set(true);
        let _ = b.app.emit("airdrop", json!({ "sent": sent, "paths": b.paths, "error": error }));
    }
}
thread_local! {
    /// The running services and who listens to each (a service does not hold on to its listener). Main thread only.
    static RUNNING: RefCell<Vec<(Retained<NSSharingService>, Retained<Ending>)>> = const { RefCell::new(Vec::new()) };
}
/// Opens AirDrop's window with these files of Send; how it ended comes later, as the event "airdrop".
#[tauri::command]
pub async fn airdrop_send(app: tauri::AppHandle, paths: Vec<String>) -> AppResult<()> {
    if paths.is_empty() { return Err("Choose files to send.".into()); }
    {
        let queue = app.state::<crate::SendQueue>();
        let queue = queue.0.lock().map_err(crate::err)?;
        if paths.iter().any(|p| !queue.iter().any(|s| s.path == *p)) { return Err("A selected file is no longer in Send.".into()); }
    }
    if let Some(gone) = paths.iter().find(|p| !std::path::Path::new(p).exists()) { return Err(format!("Cannot open {}.", std::path::Path::new(gone).file_name().unwrap_or_default().to_string_lossy())); }
    crate::shell::ask(move |mtm| {
        let service = NSSharingService::sharingServiceNamed(unsafe { NSSharingServiceNameSendViaAirDrop }).ok_or("This Mac has no AirDrop.")?;
        let urls: Vec<Retained<AnyObject>> = paths.iter().map(|p| Retained::into_super(Retained::into_super(NSURL::fileURLWithPath(&NSString::from_str(p))))).collect();
        let items = NSArray::from_retained_slice(&urls);
        if !unsafe { service.canPerformWithItems(Some(&items)) } { return Err("AirDrop is not available. Turn on Wi-Fi and Bluetooth, then try again.".to_string()); }
        let ending = Ending::new(mtm, Batch { app, paths, over: Cell::new(false) });
        service.setDelegate(Some(ProtocolObject::from_ref(&*ending)));
        // Sora has no window of its own in front: without this AirDrop's would open behind the app in use.
        #[allow(deprecated)]
        NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
        unsafe { service.performWithItems(&items) };
        RUNNING.with_borrow_mut(|r| { r.retain(|(_, e)| !e.ivars().over.get()); r.push((service, ending)); });
        Ok(())
    }).unwrap_or_else(|| Err("AirDrop could not open.".into()))
}
