fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    #[cfg(windows)]
    if let Err(e) = winresource::WindowsResource::new().set_icon("assets/icon.ico").set("ProductName", "Cartograph").set("FileDescription", "Cartograph, a map editor for Beyond All Reason").compile() {
        println!("cargo:warning=no program icon: {e}");
    }
}
