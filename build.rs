fn main() {
    println!("cargo:rerun-if-changed=assets/app.ico");
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/app.ico");
        res.set("ProductName", "tinyasrSub");
        res.set("FileDescription", "tinyasrSub offline subtitle translator");
        res.set("CompanyName", "tinyasrSub");
        res.set("LegalCopyright", "Apache License 2.0");
        if let Err(e) = res.compile() {
            println!("cargo:warning=could not embed Windows resources: {e}");
        }
    }
}
