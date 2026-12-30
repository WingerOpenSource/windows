fn main() {
    println!("cargo:rerun-if-changed=assets/app.ico");
    #[cfg(target_os = "windows")]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/app.ico");
        res.set("ProductName", "Winger Dash Setup");
        res.set("FileDescription", "Winger Dash Launcher Setup");
        res.set("CompanyName", "WingerOpenSource");
        res.set("LegalCopyright", "GNU GPL v3.0");
        if let Err(e) = res.compile() {
            eprintln!("cargo:warning=failed to compile Windows resources: {e}");
        }
    }
}
