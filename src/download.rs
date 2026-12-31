use crate::php;
use anyhow::{Context, Result, bail, ensure};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicBool, Ordering};
use std::{
    fs, io,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

const BASE: &str = "https://downloads.php.net/~windows/releases/";

#[derive(Debug, Serialize, Clone)]
pub struct Package {
    pub file: String,
    version: String,
    ts: bool,
    bits: u32,
    compiler: String,
    size: String,
    hash: Option<String>,
}

fn parse(name: &str) -> Option<Package> {
    let (prefix, suffix) = name
        .strip_prefix("php-")?
        .strip_suffix(".zip")?
        .split_once("-Win32-")?;
    let ts = !prefix.ends_with("-nts");
    let ver = prefix.trim_end_matches("-nts");
    if php::version(ver)? < [7, 4, 0] {
        return None;
    }
    let (compiler, arch) = suffix.split_once('-')?;
    let number = compiler
        .strip_prefix("vs")
        .or_else(|| compiler.strip_prefix("vc"))?;
    if number.is_empty() || !number.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let bits = match arch {
        "x64" => 64,
        "x86" => 32,
        _ => return None,
    };
    Some(Package {
        file: name.into(),
        version: ver.into(),
        ts,
        bits,
        compiler: compiler.to_uppercase(),
        size: String::new(),
        hash: None,
    })
}

fn fetch(
    rel: &str,
    dest: &Path,
    cap: u64,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u64),
) -> Result<()> {
    ensure!(!cancel.load(Ordering::Relaxed), "已取消下载");
    let sys = PathBuf::from(std::env::var_os("SystemRoot").context("缺少 SystemRoot")?)
        .join("System32/curl.exe");
    let mut child = Command::new(sys)
        .creation_flags(php::NO_WINDOW)
        .args([
            "-q",
            "-fsSL",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--connect-timeout",
            "15",
            "--max-time",
            if cap > 10_000_000 { "600" } else { "45" },
            "--max-filesize",
        ])
        .arg(cap.to_string())
        .arg("-o")
        .arg(dest)
        .arg(format!("{BASE}{rel}"))
        .stderr(Stdio::piped())
        .spawn()
        .context("需要 Windows 自带的 curl.exe")?;
    while child.try_wait()?.is_none() {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            bail!("已取消下载");
        }
        std::thread::sleep(Duration::from_millis(250));
        if let Ok(meta) = dest.metadata() {
            progress(meta.len());
        }
    }
    let result = child.wait_with_output()?;
    ensure!(
        result.status.success(),
        "下载失败：{}",
        String::from_utf8_lossy(&result.stderr).trim()
    );
    Ok(())
}

pub fn catalog(history: bool, cancel: &AtomicBool) -> Result<Vec<Package>> {
    let temp = tempfile::tempdir()?;
    let index = temp.path().join("index");
    fetch(
        if history {
            "archives/"
        } else {
            "releases.json"
        },
        &index,
        9_000_000,
        cancel,
        |_| {},
    )?;
    let text = fs::read_to_string(index)?;
    let mut list = Vec::new();
    if history {
        for href in text.split("href=\"").skip(1) {
            if let Some(p) = href.split_once('"').and_then(|(name, _)| parse(name)) {
                list.push(p);
            }
        }
    } else {
        let index: serde_json::Value = serde_json::from_str(&text)?;
        for branch in index
            .as_object()
            .context("发布列表格式错误")?
            .values()
            .filter_map(|v| v.as_object())
        {
            for build in branch.values() {
                let zip = &build["zip"];
                if let Some(mut p) = zip["path"].as_str().and_then(parse)
                    && let Some(hash) = zip["sha256"].as_str()
                {
                    p.hash = Some(hash.to_ascii_lowercase());
                    p.size = zip["size"].as_str().unwrap_or("").to_string();
                    list.push(p);
                }
            }
        }
    }
    list.sort_by_key(|p| std::cmp::Reverse((php::version(&p.version), p.bits, p.ts)));
    ensure!(!list.is_empty(), "未找到 Windows 发行包");
    Ok(list)
}

fn extract(path: &Path, dir: &Path) -> Result<()> {
    let mut zip = zip::ZipArchive::new(fs::File::open(path)?)?;
    ensure!(zip.len() < 6000, "压缩包文件数量异常");
    let mut remaining = 600 * 1024 * 1024u64;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        let relative = entry.enclosed_name().context("压缩包路径错误")?;
        ensure!(
            !entry.is_symlink()
                && relative
                    .components()
                    .all(|p| matches!(p, std::path::Component::Normal(_)))
                && !relative.to_string_lossy().contains(':'),
            "不允许的压缩包条目"
        );
        let out = dir.join(relative);
        if entry.is_dir() {
            fs::create_dir_all(out)?;
            continue;
        }
        remaining = remaining.checked_sub(entry.size()).context("压缩包过大")?;
        fs::create_dir_all(out.parent().unwrap())?;
        let mut file = fs::File::create_new(out)?;
        let limit = entry.size();
        let written = io::copy(&mut io::Read::take(&mut entry, limit + 1), &mut file)?;
        ensure!(written == limit, "文件大小异常");
    }
    Ok(())
}

pub fn install(
    root: &Path,
    p: &Package,
    cancel: &AtomicBool,
    mut status: impl FnMut(String),
) -> Result<String> {
    let parent = root.join("php");
    let mut id = format!("php{}", p.version);
    if !p.ts || p.bits != 64 {
        id.push_str(&format!(
            "-{}-x{}",
            if p.ts { "ts" } else { "nts" },
            if p.bits == 64 { 64 } else { 86 }
        ));
    }
    if parent.join(&id).exists() {
        bail!("{id} 目录已存在，未覆盖任何文件");
    }
    let temp = tempfile::tempdir_in(&parent)?;
    let archive = temp.path().join("php.zip");
    let stage = temp.path().join("runtime");
    let rel = if p.hash.is_some() {
        p.file.clone()
    } else {
        format!("archives/{}", p.file)
    };
    status("正在连接 PHP 官方服务器…".into());
    fetch(&rel, &archive, 150 * 1024 * 1024, cancel, |bytes| {
        status(format!(
            "正在下载 PHP {} · {:.1} MB  {}",
            p.version,
            bytes as f64 / 1048576.0,
            if p.size.is_empty() {
                String::new()
            } else {
                format!("/ {}", p.size)
            }
        ))
    })?;
    ensure!(!cancel.load(Ordering::Relaxed), "已取消下载");
    if let Some(expected) = &p.hash {
        status("正在校验 SHA-256…".into());
        let mut hash = Sha256::new();
        io::copy(&mut fs::File::open(&archive)?, &mut hash)?;
        ensure!(
            format!("{:x}", hash.finalize()) == *expected,
            "SHA-256 与官方发布值不一致，已取消安装"
        );
    }
    status("正在解压并验证 PHP…".into());
    extract(&archive, &stage)?;
    ensure!(!cancel.load(Ordering::Relaxed), "已取消下载");
    let info = php::probe(&stage, None)?;
    ensure!(
        info.version == p.version && info.ts == p.ts && info.bits == p.bits,
        "PHP 版本或架构与所选内容不一致"
    );
    let ini = php::init_ini(&stage)?;
    php::probe(&stage, Some(&ini))?;
    ensure!(!cancel.load(Ordering::Relaxed), "已取消下载");
    fs::rename(stage, parent.join(&id))?;
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filenames() {
        assert_eq!(parse("php-8.1.33-Win32-vs16-x64.zip").unwrap().bits, 64);
        assert!(!parse("php-8.1.33-nts-Win32-vs16-x86.zip").unwrap().ts);
        for s in [
            "php-8.1.33-rc1-Win32-vs16-x64.zip",
            "php-8.1.33-Win32-../-x64.zip",
            "php-devel-pack-8.2.1-Win32-vs16-x64.zip",
        ] {
            assert!(parse(s).is_none())
        }
    }
    #[test]
    #[ignore = "downloads a real PHP archive to a temporary folder"]
    fn official_install() {
        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir(tmp.path().join("php")).unwrap();
        let cancel = AtomicBool::new(false);
        let pkgs = catalog(false, &cancel).unwrap();
        let package = pkgs
            .iter()
            .find(|p| p.version.starts_with("8.2.") && !p.ts && p.bits == 64)
            .unwrap();
        let installed = install(tmp.path(), package, &cancel, |s| println!("{s}")).unwrap();
        assert_eq!(
            php::inspect(&tmp.path().join("php").join(installed))
                .unwrap()
                .version,
            package.version
        );
        assert!(
            catalog(true, &cancel)
                .unwrap()
                .iter()
                .any(|p| p.version == "8.1.33")
        );
    }
    #[test]
    fn cancelled_install_keeps_directory_clean() {
        let tmp = tempfile::tempdir().unwrap();
        let parent = tmp.path().join("php");
        fs::create_dir(&parent).unwrap();
        let package = parse("php-8.1.33-Win32-vs16-x64.zip").unwrap();
        assert!(install(tmp.path(), &package, &AtomicBool::new(true), |_| {}).is_err());
        assert_eq!(fs::read_dir(parent).unwrap().count(), 0);
    }
}
