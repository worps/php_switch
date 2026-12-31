use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=ui/app.ico");
    println!("cargo:rerun-if-changed=ui/app.rc");
    let dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let (out, result) = match env::var("CARGO_CFG_TARGET_ENV").as_deref() {
        Ok("msvc") => {
            let out = dir.join("app.res");
            let result = find_msvc_tools::find(&env::var("TARGET").unwrap(), "rc.exe")
                .unwrap_or_else(|| Command::new("rc.exe"))
                .args(["/nologo", "/fo"])
                .arg(&out)
                .arg(r"ui\app.rc")
                .status();
            (out, result)
        }
        Ok("gnu") => {
            let out = dir.join("app.o");
            let result = Command::new("windres.exe")
                .args([
                    "--preprocessor=cmd.exe /d /c type",
                    "-i",
                    r"ui\app.rc",
                    "-O",
                    "coff",
                    "-o",
                ])
                .arg(&out)
                .status();
            (out, result)
        }
        _ => return,
    };
    if matches!(result, Ok(code) if code.success()) {
        println!("cargo:rustc-link-arg-bin=php-switch={}", out.display());
    } else {
        println!("cargo:warning=Could not embed application icon: {result:?}");
    }
}
