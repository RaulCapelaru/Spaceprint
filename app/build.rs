// Embeds the application icon and version info into spaceprint.exe (Windows only).
// A failure here is never fatal: the app still builds, just without the embedded icon.
fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("ProductName", "Spaceprint");
        res.set("FileDescription", "Spaceprint - disk analyzer and program uninstaller");
        if let Err(e) = res.compile() {
            println!("cargo:warning=could not embed the icon: {e}");
        }
    }
    println!("cargo:rerun-if-changed=assets/icon.ico");
}
