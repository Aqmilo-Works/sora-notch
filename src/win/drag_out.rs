//! The Windows side of drag_out (drag_out.rs), its `os` module. Everything else there is shared.
#![allow(unused_imports)]
use super::*;

#[path = "drag_ghost.rs"]
mod ghost;
use std::{cell::Cell, rc::Rc};
use windows::{core::{implement, HSTRING, HRESULT}, Win32::{Foundation::{BOOL, POINT, DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS, S_OK}, System::{Com::IDataObject, Ole::{IDropSource, IDropSource_Impl, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE, DoDragDrop, OleInitialize, OleUninitialize}, SystemServices::{MODIFIERKEYS_FLAGS, MK_LBUTTON, MK_RBUTTON}}, UI::{Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON}, Shell::{Common::ITEMIDLIST, ILFree, IShellItem, IShellItemArray, SHCreateItemFromParsingName, SHCreateShellItemArrayFromIDLists, SHParseDisplayName, BHID_DataObject}, WindowsAndMessaging::{GetAncestor, GetCursorPos, GetSystemMetrics, GetWindowThreadProcessId, WindowFromPoint, GA_ROOT, SM_SWAPBUTTON}}}};
#[implement(IDropSource)]
/// `inside`: where the files were let go, when that was over Sora's own window.
pub(super) struct FileSource { bounds: (i32,i32,i32,i32), inside: Rc<Cell<Option<(i32,i32)>>>, ghost: Option<ghost::Ghost> }
impl IDropSource_Impl for FileSource_Impl {
 fn QueryContinueDrag(&self, escape: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
  if let Some(g)=&self.ghost { g.follow(); }
  // Escape, or the other button, calls it off, as everywhere in Windows.
  if escape.as_bool() || keys.0 & MK_RBUTTON.0 != 0 { return DRAGDROP_S_CANCEL; }
  if keys.0 & MK_LBUTTON.0 == 0 {
   let mut p=POINT::default();
   if unsafe { GetCursorPos(&mut p) }.is_err() { return DRAGDROP_S_CANCEL; }
   let (x,y,r,b)=self.bounds;
   // Inside only when Sora's window is really what is there: another app beside or over the notch gets the drop.
   return if p.x>=x && p.x<r && p.y>=y && p.y<b && unsafe { ours(p) } { self.inside.set(Some((p.x-x,p.y-y))); DRAGDROP_S_CANCEL } else { DRAGDROP_S_DROP };
  }
  S_OK
 }
 fn GiveFeedback(&self, _: DROPEFFECT) -> HRESULT { if let Some(g)=&self.ghost { g.follow(); } DRAGDROP_S_USEDEFAULTCURSORS }
}
unsafe fn ours(p: POINT) -> bool {
 let mut owner=0u32;
 GetWindowThreadProcessId(GetAncestor(WindowFromPoint(p),GA_ROOT),Some(&mut owner));
 owner==std::process::id()
}
/// The mouse button that drags is still down (it may be let go before the drag reaches this thread).
fn button_down() -> bool {
 unsafe { let key=if GetSystemMetrics(SM_SWAPBUTTON)!=0 { VK_RBUTTON } else { VK_LBUTTON }; GetAsyncKeyState(key.0 as i32) < 0 }
}
/// The files as one object another app can take: a single item, or a shell array of several.
unsafe fn data_of(paths: &[String]) -> crate::AppResult<IDataObject> {
 if let [path]=paths {
  let item:IShellItem=SHCreateItemFromParsingName(&HSTRING::from(path.as_str()),None).map_err(crate::err)?;
  return item.BindToHandler(None,&BHID_DataObject).map_err(crate::err);
 }
 let mut ids:Vec<*const ITEMIDLIST>=Vec::with_capacity(paths.len());
 let result=(||{
  for path in paths {
   let mut id:*mut ITEMIDLIST=std::ptr::null_mut();
   SHParseDisplayName(&HSTRING::from(path.as_str()),None,&mut id,0,None).map_err(crate::err)?;
   ids.push(id);
  }
  let items:IShellItemArray=SHCreateShellItemArrayFromIDLists(&ids).map_err(crate::err)?;
  items.BindToHandler(None,&BHID_DataObject).map_err(crate::err)
 })();
 for id in ids { ILFree(Some(id)); }
 result
}
pub(super) fn drag(paths: &[String], bounds: (i32,i32,i32,i32)) -> crate::AppResult<DragEnd> {
 // A quick flick already ended: starting now would drop the files on whatever is under the pointer.
 if !button_down() { return Ok(DragEnd::default()); }
 unsafe {
  OleInitialize(None).map_err(crate::err)?;
  struct OleGuard;impl Drop for OleGuard { fn drop(&mut self){unsafe {OleUninitialize()}} }
  let _guard=OleGuard;
  let data=data_of(paths)?;
  let inside=Rc::new(Cell::new(None));
  let source:IDropSource=FileSource{bounds,inside:inside.clone(),ghost:ghost::Ghost::new(paths)}.into();
  let mut effect=DROPEFFECT_NONE;
  let status=DoDragDrop(&data,&source,DROPEFFECT_COPY,&mut effect);
  if status.is_err(){return Err(format!("Windows drag failed: {status:?}"))}
  Ok(DragEnd{accepted:status==DRAGDROP_S_DROP && effect.0 & DROPEFFECT_COPY.0 != 0,at:inside.get()})
 }
}
/// The drag, start to drop (DoDragDrop waits until it is over).
pub(super) fn start_drag(paths: &[String], bounds: (i32,i32,i32,i32), _window: &tauri::WebviewWindow, done: Box<dyn FnOnce(crate::AppResult<DragEnd>) + Send>) { done(drag(paths, bounds)) }
