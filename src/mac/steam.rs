//! The macOS side of steam (steam.rs), its `os` module. Everything else there is shared.
#![allow(unused_imports)]
use super::*;

/// Steam's folder on macOS.
pub(super) fn steam_dir() -> Option<PathBuf> { std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support/Steam")).filter(|p| p.join("steamapps").is_dir()) }
/// The library's `steamapps` folder and the game's own folder in it, from a running program's path (pure; tested).
fn library_of(path: &str) -> Option<(PathBuf, String)> {
    let (library, rest) = path.split_once("/steamapps/common/")?;
    Some((PathBuf::from(library).join("steamapps"), rest.split('/').next().filter(|d| !d.is_empty())?.to_string()))
}
/// The game Steam is running now (0 for none): the open app that lives in a Steam library, by its folder's manifest.
#[tauri::command]
pub fn steam_running() -> u32 {
    let paths: Vec<String> = objc2::rc::autoreleasepool(|_| objc2_app_kit::NSWorkspace::sharedWorkspace().runningApplications().iter()
        .filter_map(|a| a.bundleURL().or_else(|| a.executableURL())?.path().map(|p| p.to_string())).collect());
    paths.iter().filter_map(|p| library_of(p)).find_map(|(library, folder)| {
        std::fs::read_dir(library).ok()?.flatten().filter(|f| f.file_name().to_string_lossy().starts_with("appmanifest_"))
            .filter_map(|f| std::fs::read_to_string(f.path()).ok())
            .find(|t| field(t, "installdir").is_some_and(|d| d.eq_ignore_ascii_case(&folder)))
            .and_then(|t| field(&t, "appid")?.parse().ok())
    }).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_running_game_is_known_by_its_folder() {
        assert_eq!(super::library_of("/Volumes/Games/SteamLibrary/steamapps/common/Hades II/Hades II.app"), Some(("/Volumes/Games/SteamLibrary/steamapps".into(), "Hades II".into())));
        assert_eq!(super::library_of("/Applications/Steam.app"), None);
    }
}
