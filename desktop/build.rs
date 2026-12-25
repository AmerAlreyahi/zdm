//! Gives the Windows program its icon and name.
fn main() {
    println!("cargo::rerun-if-changed=../assets/icons/zdm.ico");
    #[cfg(windows)]
    winresource::WindowsResource::new()
        .set_icon("../assets/icons/zdm.ico")
        .set("ProductName", "Zero Download Manager")
        .set("FileDescription", "Zero Download Manager")
        .set("LegalCopyright", "Copyright (c) 2026 Amer Alreyahi, MIT licence")
        .compile()
        .expect("the icon of the program");
}
