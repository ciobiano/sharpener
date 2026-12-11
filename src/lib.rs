//! Sharpener: a native infinite canvas for planning, working and sketching.

pub mod app;
pub mod assets;
pub mod comments;
pub mod connector;
pub mod demo;
pub mod editor;
pub mod fonts;
pub mod geom;
pub mod history;
pub mod ink;
pub mod io;
pub mod layout;
pub mod library;
#[cfg(target_os = "macos")]
pub mod macos;
pub mod mcp;
pub mod model;
pub mod options;
pub mod project;
pub mod render;
pub mod session;
pub mod text;
pub mod theme;
pub mod tokens;
pub mod ui;
pub mod vector;

/// The settings folder: `Sharpener` in the platform's config folder, or `sharpener` on Linux,
/// where those names are lower case. Sketch's `sketch-rs` folder moves there the first time.
pub fn config_dir() -> Option<std::path::PathBuf> {
    dirs::config_dir().map(|base| config_dir_in(&base))
}

fn config_dir_in(base: &std::path::Path) -> std::path::PathBuf {
    let name = if cfg!(target_os = "linux") {
        "sharpener"
    } else {
        "Sharpener"
    };
    project::adopt_old_root(base.join("sketch-rs"), base.join(name))
}

/// `$SHARPENER_<name>`, else the names from before the renames: `$SKETCH_RS_<name>` (Sketch),
/// then `$PAPER_RS_<name>` (paper-rs).
pub fn env_var(name: &str) -> Option<std::ffi::OsString> {
    std::env::var_os(format!("SHARPENER_{name}"))
        .or_else(|| std::env::var_os(format!("SKETCH_RS_{name}")))
        .or_else(|| std::env::var_os(format!("PAPER_RS_{name}")))
}

#[cfg(test)]
mod tests {
    #[test]
    fn settings_folder_from_sketch_moves_once() {
        let base =
            std::env::temp_dir().join(format!("sharpener-config-{:016x}", fastrand::u64(..)));
        std::fs::create_dir_all(base.join("sketch-rs")).unwrap();
        std::fs::write(base.join("sketch-rs/author.json"), "{}").unwrap();
        let dir = super::config_dir_in(&base);
        assert_eq!(dir.file_name().unwrap().to_ascii_lowercase(), "sharpener");
        assert!(dir.join("author.json").is_file());
        assert!(!base.join("sketch-rs").exists());
        assert_eq!(super::config_dir_in(&base), dir);
        std::fs::remove_dir_all(base).ok();
    }
}
