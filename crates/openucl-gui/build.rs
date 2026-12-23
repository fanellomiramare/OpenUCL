//! Puts the icon and the name in the Windows program file.

fn main() {
    println!("cargo:rerun-if-changed=../../assets/openucl.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows") {
        let result = winresource::WindowsResource::new()
            .set_icon("../../assets/openucl.ico")
            .set("ProductName", "OpenUCL")
            .set("FileDescription", "OpenUCL")
            .compile();
        // Without a resource compiler the program still works, only without its icon in Explorer.
        if let Err(error) = result {
            println!("cargo:warning=no icon in the program file: {error}");
        }
    }
}
