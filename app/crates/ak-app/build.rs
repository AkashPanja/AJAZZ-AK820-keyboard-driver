fn main() {
    slint_build::compile_with_config("ui/app.slint", slint_build::CompilerConfiguration::new().with_style("fluent".into()))
        .expect("slint build failed");
    // Embed the application icon and version info in the exe (MinGW windres).
    println!("cargo:rerun-if-changed=ui/app.rc");
    println!("cargo:rerun-if-changed=ui/icon.ico");
    let out = std::env::var("OUT_DIR").unwrap();
    let obj = format!("{out}/app_res.o");
    let ok = std::process::Command::new("windres")
        .args(["ui/app.rc", "-O", "coff", "-o", &obj])
        .status().map(|s| s.success()).unwrap_or(false);
    if ok { println!("cargo:rustc-link-arg-bins={obj}"); } else { println!("cargo:warning=windres not found; exe has no icon"); }
}
