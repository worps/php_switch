//! Stable CLI entry point. Resolve on every invocation, even in an existing terminal.
use std::{
    env, fs, io,
    process::{self, Command},
};

fn run() -> io::Result<i32> {
    let exe = env::current_exe()?;
    let bin = exe.parent().unwrap();
    let name = fs::read_to_string(bin.join("active.txt"))?;
    let name = name.trim();
    if !name.starts_with("php")
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid selection",
        ));
    }
    let dir = bin.parent().unwrap().join("php").join(name);
    let path = env::var_os("PATH").unwrap_or_default();
    let path = env::join_paths(std::iter::once(dir.clone()).chain(env::split_paths(&path)))
        .map_err(io::Error::other)?;
    let status = Command::new(dir.join("php.exe"))
        .args(env::args_os().skip(1))
        .env("PATH", path)
        .env("PHPRC", &dir)
        .env_remove("PHP_INI_SCAN_DIR")
        .status()?;
    Ok(status.code().unwrap_or(1))
}

fn main() {
    match run() {
        Ok(code) => process::exit(code),
        Err(err) => {
            eprintln!("PHP Switch: {err}. Open PHP Switch and select an installed version.");
            process::exit(1)
        }
    }
}
