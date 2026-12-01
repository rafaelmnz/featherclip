// Windows resources: the app icon (resource 1), the tray icons for dark and light taskbars
// (2 and 3, the top-bar mark), the manifest
// (per-monitor DPI, common controls 6, no elevation) and the version information.
// Compiled with `llvm-rc` when cross-compiling (tools/cargo-windows.sh sets RC) or `rc` on
// Windows, and handed to the linker as a .res file.
use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=FeatherClip.ico");
    println!("cargo:rerun-if-changed=tray-dark-taskbar.ico");
    println!("cargo:rerun-if-changed=tray-light-taskbar.ico");
    println!("cargo:rerun-if-changed=FeatherClip.manifest");
    println!("cargo:rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let version = env::var("CARGO_PKG_VERSION").unwrap();
    let mut numbers: Vec<u16> = version.split(['.', '-']).filter_map(|part| part.parse().ok()).take(3).collect();
    numbers.resize(4, 0);
    let numeric = numbers.iter().map(u16::to_string).collect::<Vec<_>>().join(",");
    let quote = |path: PathBuf| path.display().to_string().replace('\\', "\\\\");
    let script = format!(
        r#"1 ICON "{icon}"
2 ICON "{tray_dark}"
3 ICON "{tray_light}"
1 24 "{manifest}"
1 VERSIONINFO
FILEVERSION {numeric}
PRODUCTVERSION {numeric}
FILEOS 0x40004
FILETYPE 1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "CompanyName", "FeatherClip"
      VALUE "FileDescription", "FeatherClip"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "FeatherClip"
      VALUE "LegalCopyright", "AGPL-3.0-or-later"
      VALUE "OriginalFilename", "FeatherClip.exe"
      VALUE "ProductName", "FeatherClip"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#,
        icon = quote(root.join("FeatherClip.ico")),
        tray_dark = quote(root.join("tray-dark-taskbar.ico")),
        tray_light = quote(root.join("tray-light-taskbar.ico")),
        manifest = quote(root.join("FeatherClip.manifest")),
    );
    let rc_file = out.join("featherclip.rc");
    let res_file = out.join("featherclip.res");
    fs::write(&rc_file, script).unwrap();
    let compiler = env::var("RC").unwrap_or_else(|_| if cfg!(windows) { "rc".into() } else { "llvm-rc".into() });
    let status = Command::new(&compiler)
        .arg("/nologo")
        .arg(format!("/fo{}", res_file.display()))
        // A path starting with "/" (macOS) would be read as an option without "--".
        .args(if cfg!(windows) { &[][..] } else { &["--"][..] })
        .arg(&rc_file)
        .status()
        .unwrap_or_else(|error| panic!("could not run the resource compiler {compiler}: {error}"));
    assert!(status.success(), "{compiler} failed");
    println!("cargo:rustc-link-arg-bins={}", res_file.display());
}
