fn main() {
    let mut windows = tauri_build::WindowsAttributes::new();
    // Backups need an administrator. Debug builds start without one, so that the pages can be tried quickly.
    if std::env::var("PROFILE").as_deref() == Ok("release") {
        windows = windows.app_manifest(include_str!("admin.manifest"));
    }
    println!("cargo:rerun-if-changed=admin.manifest");
    tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows)).expect("tauri build");
}
