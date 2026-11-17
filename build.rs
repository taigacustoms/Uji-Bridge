//! The icon of the Windows program and the data that Explorer shows in its
//! properties (the version comes from Cargo.toml).

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    println!("cargo:rerun-if-changed=icon/Uji-Bridge.ico");
    let mut res = winresource::WindowsResource::new();
    res.set_icon("icon/Uji-Bridge.ico")
        .set("FileDescription", "Uji-Bridge")
        .set("ProductName", "Uji-Bridge")
        .set("OriginalFilename", "Uji-Bridge.exe")
        .set("LegalCopyright", "GPL-3.0-or-later");
    // A computer with no Windows SDK still builds the program, with no icon.
    if let Err(e) = res.compile() {
        println!("cargo:warning=The program has no icon: {e}");
    }
}
