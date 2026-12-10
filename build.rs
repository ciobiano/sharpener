//! Embeds the app icon and name in the Windows executables, so Explorer, the taskbar, Start and
//! Task Manager show Sharpener rather than a blank program. `cargo run --example gen-linux-icons`
//! writes the icon. Other platforms get nothing from this script.

fn main() {
    println!("cargo:rerun-if-changed=packaging/windows/sharpener.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon("packaging/windows/sharpener.ico")
        .set("ProductName", "Sharpener")
        .set("FileDescription", "Sharpener")
        .set(
            "LegalCopyright",
            "Copyright © 2026 Raphael Obiano. Based on Sketch by Michael Shimeles.",
        );
    res.compile()
        .expect("embed the Windows icon and version info");
}
