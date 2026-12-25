//! Where the settings are kept, and starting at login.

use std::path::PathBuf;

const ID: &str = env!("CARGO_PKG_NAME");

fn config() -> PathBuf {
    let set = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute());
    set.unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config"))
}

pub fn dir() -> PathBuf {
    config().join(ID)
}

fn entry() -> PathBuf {
    config().join("autostart").join(format!("{ID}.desktop"))
}

pub fn autostart() -> bool {
    entry().exists()
}

pub fn set_autostart(on: bool) {
    let path = entry();
    if !on {
        let _ = std::fs::remove_file(path);
        return;
    }
    let Ok(exe) = std::env::current_exe() else { return };
    // Quoted as the desktop entries' own rules want it.
    let exe: String = exe.display().to_string().chars().flat_map(quoted).collect();
    let text = format!("[Desktop Entry]\nType=Application\nName={}\nExec=\"{exe}\"\nIcon={ID}\n", crate::NAME);
    let _ = path.parent().map(std::fs::create_dir_all);
    let _ = std::fs::write(path, text);
}

fn quoted(c: char) -> Vec<char> {
    match c {
        '"' | '`' | '$' => vec!['\\', '\\', c],
        '\\' => vec!['\\'; 4],
        '%' => vec!['%', '%'],
        _ => vec![c],
    }
}
