// Adds the Radiyo icon and product names to the Windows executable, so
// Explorer and the taskbar show the real icon instead of the generic one.
fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/branding/radiyo.ico");
    res.set("ProductName", "Radiyo");
    res.set("FileDescription", "Radiyo — live radio for the desktop");
    res.set("LegalCopyright", "Apache-2.0");
    if let Err(err) = res.compile() {
        println!("cargo:warning=could not embed the Windows icon: {err}");
    }
}
