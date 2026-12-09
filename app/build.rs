// Embed the comctl32 v6 side-by-side manifest into the PE.
//
// The modern common file dialogs (GetOpenFileNameW / GetSaveFileNameW) hard
// fast-fail (0xC0000409) in a process without this activation context — the
// 2019 TinyTask carries the same manifest.
use std::env;
use std::fs;
use std::path::PathBuf;

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity type="win32" name="RustyTask" version="1.7.7.0" processorArchitecture="*" />
  <description>Windows Shell</description>
  <!-- per-monitor v2 DPI awareness: without this the OS virtualizes our
       window on high-DPI displays, which collapses the window layout (the
       toolbar area renders empty). -->
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2, Unaware</dpiAwareness>
    </windowsSettings>
  </application>
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" language="*" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" version="6.0.0.0"/>
    </dependentAssembly>
  </dependency>
</assembly>
"#;

fn main() {
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let manifest_path = out.join("tinytask_rs.manifest");
    fs::write(&manifest_path, MANIFEST).expect("write manifest");

    // MSVC link.exe merges the manifest into the PE's RT_MANIFEST resource
    // (/MANIFESTINPUT requires /MANIFEST:EMBED).
    println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg=/MANIFESTINPUT:{}", manifest_path.display());
    println!("cargo:rerun-if-changed=build.rs");
}