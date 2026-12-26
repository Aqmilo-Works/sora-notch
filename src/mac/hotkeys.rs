//! System-wide shortcuts on a Mac (Carbon's RegisterEventHotKey, what Mac apps use for them): no permission is needed, and
//! the keys do not reach the app in front. Presses are counted here and read by whoever registered them.
use std::{collections::HashMap, ffi::c_void, sync::Mutex};

#[repr(C)] #[derive(Clone, Copy, Default)] struct KeyId { signature: u32, id: u32 }
#[repr(C)] struct Kind { class: u32, kind: u32 }
#[link(name = "Carbon", kind = "framework")]
extern "C" {
    fn GetApplicationEventTarget() -> *mut c_void;
    fn InstallEventHandler(target: *mut c_void, f: extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32, n: usize, kinds: *const Kind, data: *mut c_void, out: *mut *mut c_void) -> i32;
    fn RegisterEventHotKey(key: u32, modifiers: u32, id: KeyId, target: *mut c_void, options: u32, out: *mut *mut c_void) -> i32;
    fn UnregisterEventHotKey(key: *mut c_void) -> i32;
    fn GetEventParameter(event: *mut c_void, name: u32, kind: u32, actual: *mut u32, size: usize, actual_size: *mut usize, out: *mut c_void) -> i32;
}
const SIGNATURE: u32 = u32::from_be_bytes(*b"Sora");
/// Registered shortcuts: Carbon's handle, and the presses nobody has read yet.
static KEYS: Mutex<Option<HashMap<u32, (usize, usize)>>> = Mutex::new(None);

extern "C" fn pressed(_: *mut c_void, event: *mut c_void, _: *mut c_void) -> i32 {
    let mut id = KeyId::default();
    let ok = unsafe { GetEventParameter(event, u32::from_be_bytes(*b"----"), u32::from_be_bytes(*b"hkid"), std::ptr::null_mut(), std::mem::size_of::<KeyId>(), std::ptr::null_mut(), &mut id as *mut KeyId as _) } == 0;
    if ok && id.signature == SIGNATURE { if let Ok(mut k) = KEYS.lock() { if let Some(k) = k.as_mut().and_then(|k| k.get_mut(&id.id)) { k.1 += 1; } } }
    0
}
/// Win32's modifier bits (Alt 1 for Option, Ctrl 2, Shift 4, Win 8 for Command) as Carbon's (pure; tested).
fn carbon(mods: u32) -> u32 { [(1, 0x800), (2, 0x1000), (4, 0x200), (8, 0x100)].iter().filter(|(bit, _)| mods & bit != 0).map(|(_, c)| c).sum() }
/// Takes a shortcut (a Mac key code with Win32's modifier bits) under `id`; false when macOS will not give it.
pub fn register(id: u32, mods: u32, key: u16) -> bool {
    crate::shell::ask(move |_| unsafe {
        static HANDLER: std::sync::Once = std::sync::Once::new();
        let target = GetApplicationEventTarget();
        // kEventClassKeyboard, kEventHotKeyPressed.
        HANDLER.call_once(|| { InstallEventHandler(target, pressed, 1, &Kind { class: u32::from_be_bytes(*b"keyb"), kind: 5 }, std::ptr::null_mut(), std::ptr::null_mut()); });
        let mut handle = std::ptr::null_mut();
        if RegisterEventHotKey(key as u32, carbon(mods), KeyId { signature: SIGNATURE, id }, target, 0, &mut handle) != 0 || handle.is_null() { return false; }
        let old = KEYS.lock().ok().and_then(|mut k| k.get_or_insert_with(HashMap::new).insert(id, (handle as usize, 0)));
        if let Some((old, _)) = old { UnregisterEventHotKey(old as _); }
        true
    }).unwrap_or(false)
}
pub fn unregister(id: u32) {
    let Some((handle, _)) = KEYS.lock().ok().and_then(|mut k| k.as_mut().and_then(|k| k.remove(&id))) else { return };
    crate::shell::ask(move |_| unsafe { UnregisterEventHotKey(handle as _); });
}
/// How often the shortcut was pressed since the last call.
pub fn take(id: u32) -> usize { KEYS.lock().ok().and_then(|mut k| k.as_mut().and_then(|k| k.get_mut(&id)).map(|k| std::mem::take(&mut k.1))).unwrap_or(0) }

/// The macOS virtual key code (kVK_*) for a Win32 virtual key (pure; tested).
pub fn key_code(vk: u32) -> Option<u16> {
    const LETTERS: [u16; 26] = [0x00, 0x0B, 0x08, 0x02, 0x0E, 0x03, 0x05, 0x04, 0x22, 0x26, 0x28, 0x25, 0x2E, 0x2D, 0x1F, 0x23, 0x0C, 0x0F, 0x01, 0x11, 0x20, 0x09, 0x0D, 0x07, 0x10, 0x06];
    const DIGITS: [u16; 10] = [0x1D, 0x12, 0x13, 0x14, 0x15, 0x17, 0x16, 0x1A, 0x1C, 0x19];
    const FKEYS: [u16; 20] = [0x7A, 0x78, 0x63, 0x76, 0x60, 0x61, 0x62, 0x64, 0x65, 0x6D, 0x67, 0x6F, 0x69, 0x6B, 0x71, 0x6A, 0x40, 0x4F, 0x50, 0x5A];
    Some(match vk {
        0x41..=0x5A => LETTERS[(vk - 0x41) as usize],
        0x30..=0x39 => DIGITS[(vk - 0x30) as usize],
        0x70..=0x83 => FKEYS[(vk - 0x70) as usize],
        0x20 => 0x31, 0x0D => 0x24, 0x09 => 0x30, 0x08 => 0x33, 0x2E => 0x75,
        0x24 => 0x73, 0x23 => 0x77, 0x21 => 0x74, 0x22 => 0x79,
        0x25 => 0x7B, 0x26 => 0x7E, 0x27 => 0x7C, 0x28 => 0x7D,
        // = and -
        0xBB => 0x18, 0xBD => 0x1B,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keys_and_modifiers_as_carbon_names_them() {
        assert_eq!([0x41, 0x58, 0x20, 0x7B, 0xBB, 0x2D].map(key_code), [Some(0x00), Some(0x07), Some(0x31), Some(0x6F), Some(0x18), None]);
        // Command+Shift, Control+Option.
        assert_eq!((carbon(8 | 4), carbon(2 | 1), carbon(0)), (0x300, 0x1800, 0));
        assert_eq!(take(4242), 0, "never registered");
    }
}
