//! Embeds the application icon, an application manifest (per-monitor DPI
//! awareness, common controls v6, asInvoker) and version information into
//! deepbind.exe using `windres` (MinGW). If `windres` is not available the
//! build continues without these resources and prints a warning.

use std::path::{Path, PathBuf};
use std::process::Command;

include!("src/icon_art.rs");

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity version="1.0.0.0" processorArchitecture="amd64" name="Deepbind" type="win32"/>
  <description>Deepbind</description>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
    </application>
  </compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    </windowsSettings>
  </application>
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0"
        processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
</assembly>
"#;

/// One BMP-format (DIB) icon image: header, BGRA rows bottom-up, AND mask.
fn dib(size: u32) -> Vec<u8> {
    let rgba = draw_brand_icon(size);
    let mask_row = size.div_ceil(32) * 4;
    let mut out = Vec::new();
    let header: [u32; 10] = [
        40,
        size,
        size * 2,
        1 | (32 << 16),
        0,
        size * size * 4 + mask_row * size,
        0,
        0,
        0,
        0,
    ];
    for v in header {
        out.extend_from_slice(&v.to_le_bytes());
    }
    for y in (0..size).rev() {
        for x in 0..size {
            let i = ((y * size + x) * 4) as usize;
            out.extend_from_slice(&[rgba[i + 2], rgba[i + 1], rgba[i], rgba[i + 3]]);
        }
    }
    out.extend(std::iter::repeat_n(0u8, (mask_row * size) as usize));
    out
}

fn ico(sizes: &[u32]) -> Vec<u8> {
    let images: Vec<Vec<u8>> = sizes.iter().map(|s| dib(*s)).collect();
    let mut out = Vec::new();
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&(sizes.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * sizes.len() as u32;
    for (s, img) in sizes.iter().zip(&images) {
        let dim = if *s >= 256 { 0 } else { *s as u8 };
        out.extend_from_slice(&[dim, dim, 0, 0]);
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&(img.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += img.len() as u32;
    }
    for img in images {
        out.extend(img);
    }
    out
}

/// A valid AMD64 COFF object with no sections and no symbols.
fn empty_coff() -> Vec<u8> {
    let mut v = Vec::with_capacity(24);
    v.extend_from_slice(&0x8664u16.to_le_bytes()); // Machine: AMD64
    v.extend_from_slice(&0u16.to_le_bytes()); // NumberOfSections
    v.extend_from_slice(&0u32.to_le_bytes()); // TimeDateStamp
    v.extend_from_slice(&20u32.to_le_bytes()); // PointerToSymbolTable
    v.extend_from_slice(&0u32.to_le_bytes()); // NumberOfSymbols
    v.extend_from_slice(&0u16.to_le_bytes()); // SizeOfOptionalHeader
    v.extend_from_slice(&0u16.to_le_bytes()); // Characteristics
    v.extend_from_slice(&4u32.to_le_bytes()); // empty string table
    v
}

fn rc_path(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

/// Reports resources that could not be embedded: a warning normally, a build
/// failure when DEEPBIND_REQUIRE_RESOURCES is set (release builds).
fn missing_resources(msg: &str) {
    if std::env::var_os("DEEPBIND_REQUIRE_RESOURCES").is_some() {
        panic!("{msg}");
    }
    println!("cargo:warning={msg}");
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=DEEPBIND_REQUIRE_RESOURCES");
    println!("cargo:rerun-if-changed=src/icon_art.rs");
    println!("cargo:rerun-if-env-changed=WINDRES");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR is set by cargo"));
    let icon = out.join("deepbind.ico");
    let manifest = out.join("deepbind.manifest");
    let rc = out.join("deepbind.rc");
    let obj = out.join("deepbind_res.o");
    std::fs::write(&icon, ico(&[16, 20, 24, 32, 40, 48, 64, 256])).expect("write icon");
    std::fs::write(&manifest, MANIFEST).expect("write manifest");
    let version = env!("CARGO_PKG_VERSION");
    let mut parts: Vec<u32> = version.split('.').filter_map(|p| p.parse().ok()).collect();
    parts.resize(4, 0);
    let commas = parts
        .iter()
        .map(|p| p.to_string())
        .collect::<Vec<_>>()
        .join(",");
    let script = format!(
        r#"1 ICON "{icon}"
1 24 "{manifest}"
1 VERSIONINFO
FILEVERSION {commas}
PRODUCTVERSION {commas}
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "CompanyName", "Deepbind"
      VALUE "FileDescription", "Deepbind - manual PvP macros"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "deepbind"
      VALUE "OriginalFilename", "deepbind.exe"
      VALUE "ProductName", "Deepbind"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#,
        icon = rc_path(&icon),
        manifest = rc_path(&manifest),
    );
    std::fs::write(&rc, script).expect("write rc");

    let env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    let arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    if env != "gnu" || arch != "x86_64" {
        missing_resources(
            "Resources (icon, manifest) are only embedded for x86_64 with the GNU toolchain.",
        );
        return;
    }
    // GCC links MinGW's own `default-manifest.o` into every executable. When
    // it is not language-neutral (as in WinLibs), ld cannot drop it in favour
    // of ours and the exe ends up with two conflicting manifests. `-B` makes
    // GCC find an empty object of that name here first.
    let over = out.join("mingw-override");
    std::fs::create_dir_all(&over).expect("create override dir");
    std::fs::write(over.join("default-manifest.o"), empty_coff()).expect("write empty object");
    let windres = std::env::var("WINDRES").unwrap_or_else(|_| "windres".to_string());
    let status = Command::new(&windres)
        .arg("--input")
        .arg(&rc)
        .arg("--output")
        .arg(&obj)
        .arg("--output-format=coff")
        .arg("--target=pe-x86-64")
        .status();
    match status {
        Ok(s) if s.success() => {
            println!("cargo:rustc-link-arg-bins=-B{}/", rc_path(&over));
            println!("cargo:rustc-link-arg-bins={}", obj.display());
        }
        Ok(s) => missing_resources(&format!(
            "windres failed ({s}); deepbind.exe is built without icon and manifest."
        )),
        Err(e) => missing_resources(&format!(
            "windres not found ({e}); deepbind.exe is built without icon and manifest."
        )),
    }
}
