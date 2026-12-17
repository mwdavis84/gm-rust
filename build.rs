fn main() {
    println!("cargo:rerun-if-changed=assets/branding/CrabMe.ico");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        winresource::WindowsResource::new()
            .set_icon("assets/branding/CrabMe.ico")
            .set("OriginalFilename", "CrabMe.exe")
            .set("InternalName", "CrabMe")
            .compile()
            .expect("embed CrabMe icon and Windows version information");
    }
}
