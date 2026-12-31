use std::path::PathBuf;

fn main() {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let ico_path = manifest_dir.join("../../../src-tauri/icons/icon.ico");
    println!("cargo:rerun-if-changed={}", ico_path.display());

    #[cfg(target_os = "windows")]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winres::WindowsResource::new();
        if ico_path.exists() {
            res.set_icon(&ico_path.to_string_lossy());
        }
        let version = env!("CARGO_PKG_VERSION");
        res.set("ProductName", "Forest Download");
        res.set("FileDescription", "Forest Download — Private YouTube Downloader");
        res.set("FileVersion", version);
        res.set("ProductVersion", version);
        res.set("InternalName", "forest-download");
        res.set("OriginalFilename", "forest-download.exe");
        if let Err(err) = res.compile() {
            panic!("Failed to compile Windows resources: {err}");
        }
    }
}
