//! Embeds the icon and version info into navo.exe on Windows targets.

fn main() {
    println!("cargo:rerun-if-changed=../../assets/navo.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon("../../assets/navo.ico")
        .set("ProductName", "navo")
        .set("FileDescription", "navo — terminal music player for Yandex Music and Spotify")
        .set("CompanyName", "DIY0R")
        .set("LegalCopyright", "© 2026 DIY0R · MIT License")
        .set("OriginalFilename", "navo.exe");
    if let Err(e) = res.compile() {
        println!("cargo:warning=icon not embedded: {e}");
    }
}
