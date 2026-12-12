fn main() {
    // Keep Tauri's Common Controls v6 manifest. New MinGW releases try to
    // append a second, incompatible one. Omit only that automatic input
    // for this executable, without changing the toolchain or other crates.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") {
        if let Ok(output) = std::process::Command::new("gcc").arg("-dumpspecs").output() {
            let specs = String::from_utf8_lossy(&output.stdout);
            let auto = "%{!shared:%:if-exists(default-manifest.o%s)}";
            let mut lines = specs.lines().skip_while(|s| *s != "*endfile:");
            if let Some(rule) = lines.nth(1).filter(|s| s.contains(auto)) {
                let path = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap())
                    .join("roomleft.specs");
                std::fs::write(&path, format!("*endfile:\n{}\n\n", rule.replace(auto, "")))
                    .expect("failed to prepare MinGW manifest rule");
                println!("cargo:rustc-link-arg=-specs={}", path.display());
            }
        }
    }
    tauri_build::build()
}
