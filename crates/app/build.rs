//! Gives LMUEditor.exe its icon (Windows only). A build without the resource compiler still
//! works: the window shows the icon anyway, only the file in the Explorer does not.

fn main() {
    println!("cargo:rerun-if-changed=assets/logo.ico");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/logo.ico");
        if let Err(e) = res.compile() {
            println!("cargo:warning=LMUEditor.exe built without its icon: {e}");
        }
    }
}
