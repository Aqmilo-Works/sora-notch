use std::{env, fs, path::Path};

/// Packs the chat helpers found in `modules/` into Sora.exe (see `whatsapp::module`); none found = nothing packed.
fn main() {
    // `win`: the Windows side (src/win/) is built; otherwise the macOS side (src/mac/). Check macOS from Windows with
    // tools/mac-check/mac-check.sh.
    println!("cargo::rustc-check-cfg=cfg(win)");
    let win = env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows");
    if win { println!("cargo:rustc-cfg=win"); }

    let dir = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("modules");
    // An edition with modules\ ships Chats: a half-filled folder once built a Sora.exe without WhatsApp, silently.
    if win && dir.is_dir() {
        let mut need = vec!["sora-wa.exe"];
        need.retain(|name| !dir.join(name).is_file());
        assert!(need.is_empty(), "modules\\ is missing {need:?}: Chats would be broken in this build (HANDOFF.md, Chats). sora-wa.exe comes from whatsapp\\.");
    }
    let mut list = String::from("pub static EMBEDDED: &[(&str, &[u8])] = &[\n");
    for name in ["sora-wa.exe"] {
        let p = dir.join(name);
        println!("cargo:rerun-if-changed={}", p.display());
        // Windows programs: only a Windows build carries them.
        if win && p.is_file() { list += &format!("    ({name:?}, include_bytes!({:?})),\n", p.to_string_lossy()); }
    }
    // macOS carries no helpers: Meeting and the chat apps are not offered there (platform::BETA).
    list += "];\n";

    // The built-in WhatsApp helper's whatsmeow version (pseudo-version timestamp), for chat_updates.
    let go_mod = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("whatsapp").join("go.mod");
    println!("cargo:rerun-if-changed={}", go_mod.display());
    let wa = fs::read_to_string(&go_mod).ok().and_then(|t| t.lines().find_map(|l| l.trim().strip_prefix("go.mau.fi/whatsmeow v").and_then(|v| v.split('-').nth(1)).map(str::to_string))).unwrap_or_else(|| "0".repeat(14));
    // Without it any published helper would count as newer and replace the built-in one.
    assert!(!(win && dir.is_dir() && wa.bytes().all(|b| b == b'0')), "whatsapp\\go.mod is missing: the built-in WhatsApp helper's version is unknown.");
    println!("cargo:rustc-env=SORA_WA_VERSION={wa}");

    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("embedded.rs"), list).unwrap();
    tauri_build::build()
}
