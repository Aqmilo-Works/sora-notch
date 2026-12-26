//! Folders in Send: the files inside are sent one by one, named "Folder/sub/file", as one batch with one progress.
//! What comes in with such a name is written back into folders, each part of the name cleaned first (`inbox_parts`).
use std::{collections::{HashMap, HashSet}, path::{Path, PathBuf}};

/// The most files one transfer may hold.
pub(crate) const MAX_PARTS: usize = 500;
const MAX_DEPTH: usize = 16;

/// One file to send. `source` is the Send entry it came from (the file itself, or the folder it sits in).
#[derive(Debug, Clone)]
pub(crate) struct Part { pub source: String, pub name: String, pub path: PathBuf, pub size: u64 }

fn walk(dir: &Path, prefix: &str, depth: usize, out: &mut Vec<(String, PathBuf, u64)>) -> Result<(), String> {
    if depth > MAX_DEPTH { return Err("That folder is nested too deeply.".into()); }
    let mut entries: Vec<_> = std::fs::read_dir(dir).map_err(|_| format!("Cannot read {prefix}."))?.filter_map(Result::ok).collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        // Links are left out: they could lead anywhere. So is the Finder's own note in a Mac's folder.
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_symlink() || entry.file_name() == ".DS_Store" { continue; }
        let name = format!("{prefix}/{}", entry.file_name().to_string_lossy());
        if kind.is_dir() { walk(&entry.path(), &name, depth + 1, out)?; }
        else if kind.is_file() { out.push((name, entry.path(), entry.metadata().map_or(0, |m| m.len()))); }
        if out.len() > MAX_PARTS { return Err(format!("That is more than {MAX_PARTS} files. Send a smaller folder.")); }
    }
    Ok(())
}

/// What a folder holds, for its card: total size and number of files (stops counting past the limit).
pub(crate) fn contents(path: &Path) -> (u64, u32) {
    let mut found = Vec::new();
    let _ = walk(path, "folder", 0, &mut found);
    (found.iter().map(|f| f.2).sum(), found.len() as u32)
}

/// `name`, or "name (2)" when it is already used in this batch.
fn free(name: &str, used: &mut HashSet<String>, folder: bool) -> String {
    let (stem, ext) = match name.rsplit_once('.') { Some((s, e)) if !folder && !s.is_empty() => (s.to_string(), format!(".{e}")), _ => (name.to_string(), String::new()) };
    let mut candidate = name.to_string();
    let mut n = 2;
    while !used.insert(candidate.to_lowercase()) { candidate = format!("{stem} ({n}){ext}"); n += 1; }
    candidate
}

/// Every file behind the chosen Send entries, folders opened up.
pub(crate) fn expand(paths: &[String]) -> Result<Vec<Part>, String> {
    let (mut seen, mut used, mut parts) = (HashSet::new(), HashSet::new(), Vec::new());
    for source in paths {
        if !seen.insert(source.clone()) { continue; }
        let path = Path::new(source);
        let name = path.file_name().ok_or("Not a file.")?.to_string_lossy().into_owned();
        let meta = std::fs::metadata(path).map_err(|_| format!("Cannot open {name}."))?;
        if meta.is_file() {
            parts.push(Part { source: source.clone(), name: free(&name, &mut used, false), path: path.to_path_buf(), size: meta.len() });
        } else if meta.is_dir() {
            let top = free(&name, &mut used, true);
            let mut found = Vec::new();
            walk(path, &top, 0, &mut found)?;
            if found.is_empty() { return Err(format!("{name} is empty.")); }
            parts.extend(found.into_iter().map(|(name, path, size)| Part { source: source.clone(), name, path, size }));
        } else {
            return Err(format!("{name} cannot be sent."));
        }
        if parts.len() > MAX_PARTS { return Err(format!("That is more than {MAX_PARTS} files at once.")); }
    }
    Ok(parts)
}

/// The Send entries whose every file arrived (`arrived` holds one source per file that did).
pub(crate) fn whole(parts: &[Part], arrived: &[String]) -> Vec<String> {
    let mut left: HashMap<&str, usize> = HashMap::new();
    for p in parts { *left.entry(p.source.as_str()).or_default() += 1; }
    for source in arrived { if let Some(n) = left.get_mut(source.as_str()) { *n = n.saturating_sub(1); } }
    let mut done = Vec::new();
    for p in parts { if left.get(p.source.as_str()) == Some(&0) && !done.contains(&p.source) { done.push(p.source.clone()); } }
    done
}

/// A name from the other side as safe path parts: nothing in it can leave the folder it is saved in.
pub(crate) fn inbox_parts(raw: &str) -> Vec<String> {
    let mut parts: Vec<String> = raw.split(['/', '\\']).filter(|p| !p.is_empty() && *p != "." && *p != "..").map(crate::lan_receive::safe_name).collect();
    if parts.len() > MAX_DEPTH + 1 { parts = parts.split_off(parts.len() - 1); }
    if parts.is_empty() { parts.push("file".into()); }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_open_into_named_files_and_report_what_arrived_whole() {
        let dir = tempfile::tempdir().unwrap();
        let at = |p: &str| dir.path().join(p);
        std::fs::create_dir_all(at("Folder/sub")).unwrap();
        std::fs::create_dir_all(at("other")).unwrap();
        for (p, text) in [("Folder/a.txt", "a"), ("Folder/sub/b.txt", "bb"), ("c.txt", "c"), ("other/c.txt", "c")] { std::fs::write(at(p), text).unwrap(); }
        let path = |p: &str| at(p).to_string_lossy().into_owned();
        let parts = expand(&[path("Folder"), path("c.txt"), path("other/c.txt"), path("c.txt")]).unwrap();
        assert_eq!(parts.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Folder/a.txt", "Folder/sub/b.txt", "c.txt", "c (2).txt"]);
        assert_eq!(contents(&at("Folder")), (3, 2));
        // The folder counts as sent only when everything in it arrived.
        assert_eq!(whole(&parts, &[path("Folder"), path("c.txt")]), [path("c.txt")]);
        assert_eq!(whole(&parts, &[path("Folder"), path("Folder")]), [path("Folder")]);
        std::fs::create_dir_all(at("empty")).unwrap();
        assert!(expand(&[path("empty")]).is_err());
    }

    #[test]
    fn incoming_names_cannot_leave_their_folder() {
        assert_eq!(inbox_parts("Folder/sub/b.txt"), ["Folder", "sub", "b.txt"]);
        assert_eq!(inbox_parts("../../evil.exe"), ["evil.exe"]);
        assert_eq!(inbox_parts("C:\\Windows\\..\\x"), ["C", "Windows", "x"]);
        assert_eq!(inbox_parts("..//."), ["file"]);
    }
}
