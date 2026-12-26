//! Windows: Symbol, Versionsangaben und Manifest in die .exe einbetten (unauffälliger für Virenscanner,
//! zeigt im Explorer Name und Version). Auf anderen Systemen tut das Skript nichts.

fn main() {
    println!("cargo:rerun-if-changed=windows");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    embed_windows_resources();
}

#[cfg(windows)]
fn embed_windows_resources() {
    let mut res = winresource::WindowsResource::new();
    res.set_icon("windows/icon.ico")
        .set_manifest_file("windows/app.manifest")
        .set("ProductName", "Farmeramania")
        .set("FileDescription", "Farmeramania, Farmspiel")
        .set("InternalName", "Farmeramania")
        .set("OriginalFilename", "Farmeramania.exe")
        .set("CompanyName", "Farmeramania");
    if let Err(e) = res.compile() {
        panic!("Windows-Ressourcen konnten nicht eingebettet werden: {e}");
    }
}

#[cfg(not(windows))]
fn embed_windows_resources() {}
