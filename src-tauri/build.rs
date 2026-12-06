fn main() {
    // tauri-build only tracks `tauri.conf.json` and the capability files, so a
    // replaced icon would otherwise keep the stale Windows resource embedded in
    // the executable. Declaring the icons makes the resource rebuild with them.
    println!("cargo:rerun-if-changed=icons/icon.ico");
    println!("cargo:rerun-if-changed=icons/icon.png");
    println!("cargo:rerun-if-changed=icons/32x32.png");
    println!("cargo:rerun-if-changed=icons/128x128.png");
    println!("cargo:rerun-if-changed=icons/128x128@2x.png");
    tauri_build::build()
}
