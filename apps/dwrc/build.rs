//! Puts the program's icon (`assets/icon.ico`) into the Windows executable.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("ProductName", "Digimon Worlds Re:Compiled");
        res.set("FileDescription", "Digimon Worlds Re:Compiled");
        // Without the Windows SDK's resource compiler the program still
        // builds, with a plain icon in Explorer.
        if let Err(e) = res.compile() {
            println!("cargo:warning=no icon in the executable: {e}");
        }
    }
}
