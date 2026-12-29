use std::path::Path;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/zenpen.rc");
    println!("cargo:rerun-if-changed=assets/zenpen.ico");

    if !cfg!(target_os = "windows") {
        return;
    }

    let rc_path = Path::new("assets/zenpen.rc");
    let ico_path = Path::new("assets/zenpen.ico");
    if !rc_path.exists() || !ico_path.exists() {
        return;
    }

    let windres = [
        r"C:\msys64\ucrt64\bin\windres.exe",
        r"C:\msys64\mingw64\bin\windres.exe",
        "windres",
    ]
    .into_iter()
    .find(|cand| Path::new(cand).exists() || *cand == "windres")
    .unwrap();

    let out_dir = std::env::var("OUT_DIR").expect("OUT_DIR");
    let res_obj = Path::new(&out_dir).join("zenpen_res.o");

    let status = Command::new(windres)
        .args([
            "-I",
            "assets",
            "--target=pe-x86-64",
            "-i",
            "assets/zenpen.rc",
            "-o",
            res_obj.to_str().unwrap(),
        ])
        .status();

    match status {
        Ok(s) if s.success() && res_obj.exists() => {
            println!("cargo:rustc-link-arg-bin=zenpen={}", res_obj.display());
        }
        _ => {
            println!("cargo:warning=windres skipped; PE icon not embedded");
        }
    }
}
