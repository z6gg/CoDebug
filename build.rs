fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("ProductName", "Code Debug");
        res.set("FileDescription", "Code Debug");
        res.compile().expect("windows resources");
    }
}
