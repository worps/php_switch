use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

pub const NO_WINDOW: u32 = 0x08000000;

pub fn version(s: &str) -> Option<[u16; 3]> {
    let mut parts = s.split('.');
    let numbers = [
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    ];
    (parts.next().is_none() && s.bytes().all(|c| c.is_ascii_digit() || c == b'.'))
        .then_some(numbers)
}

pub fn valid_id(id: &str) -> bool {
    let label = id
        .strip_prefix("php")
        .unwrap_or("")
        .split('-')
        .next()
        .unwrap_or("");
    version(label).is_some()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b))
        && !id.ends_with('.')
}

pub fn target(root: &Path, id: &str) -> Result<PathBuf> {
    ensure!(valid_id(id), "无效的版本目录");
    let dir = root.join("php").join(id);
    ensure!(
        dir.join("php.exe").is_file(),
        "未找到 {}",
        dir.join("php.exe").display()
    );
    Ok(dir)
}

fn staged_write(path: &Path, bytes: &[u8]) -> Result<tempfile::NamedTempFile> {
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    tmp.write_all(bytes)?;
    tmp.as_file().sync_all()?;
    Ok(tmp)
}

pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    staged_write(path, bytes)?
        .persist(path)
        .with_context(|| format!("无法写入 {}", path.display()))?;
    Ok(())
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Runtime {
    pub version: String,
    pub ts: bool,
    pub bits: u32,
    pub xdebug: Option<String>,
    pub mode: String,
    pub extensions: Vec<String>,
}

// Keep the probe short: no paths or user text cross the PHP/JSON boundary.
const INSPECT: &str = r#"echo 'SWITCH:',json_encode(['version'=>PHP_VERSION,'ts'=>(bool)PHP_ZTS,'bits'=>PHP_INT_SIZE*8,'xdebug'=>phpversion('xdebug')?:null,'mode'=>(string)ini_get('xdebug.mode'),'extensions'=>get_loaded_extensions()]);"#;

pub fn probe(dir: &Path, ini: Option<&Path>) -> Result<Runtime> {
    let mut cmd = Command::new(dir.join("php.exe"));
    if let Some(path) = ini {
        cmd.arg("-c").arg(path);
    } else {
        cmd.arg("-n");
    }
    let mut child = cmd
        .current_dir(dir)
        .env_remove("PHP_INI_SCAN_DIR")
        .env_remove("PHPRC")
        .args([
            "-d",
            "display_startup_errors=0",
            "-d",
            "log_errors=0",
            "-r",
            INSPECT,
        ])
        .creation_flags(NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context("php.exe 启动失败，请检查 Visual C++ 运行库")?;
    let start = Instant::now();
    while child.try_wait()?.is_none() {
        if start.elapsed() > Duration::from_secs(5) {
            let _ = child.kill();
            let _ = child.wait();
            bail!("PHP 启动超时");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let output = child.wait_with_output()?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    ensure!(output.status.success(), "PHP 启动错误：{}", output.status);
    let (_, json) = stdout
        .rsplit_once("SWITCH:")
        .context("无法读取 PHP 运行信息")?;
    Ok(serde_json::from_str(json.trim())?)
}

pub fn init_ini(dir: &Path) -> Result<PathBuf> {
    let ini = dir.join("php.ini");
    if !ini.exists() {
        let template = dir.join("php.ini-development");
        let text = if template.is_file() {
            fs::read_to_string(template)?
        } else {
            String::new()
        };
        let mut config = text.replace(";extension_dir = \"ext\"", "extension_dir = \"ext\"");
        if !config.lines().any(|l| l.starts_with("extension_dir")) {
            config.push_str("\r\nextension_dir = \"ext\"\r\n");
        }
        for ext in [
            "curl",
            "fileinfo",
            "gd",
            "intl",
            "mbstring",
            "mysqli",
            "openssl",
            "pdo_mysql",
            "pdo_sqlite",
            "sockets",
            "sqlite3",
            "zip",
        ] {
            if dir.join(format!("ext/php_{ext}.dll")).is_file() {
                config = config
                    .replace(
                        &format!(";extension={ext}\r"),
                        &format!("extension={ext}\r"),
                    )
                    .replace(
                        &format!(";extension={ext}\n"),
                        &format!("extension={ext}\n"),
                    );
            }
        }
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        tmp.write_all(config.as_bytes())?;
        tmp.persist_noclobber(&ini)?;
    }
    Ok(ini)
}

#[derive(Serialize)]
pub struct Installed {
    id: String,
    path: PathBuf,
    runtime: Option<Runtime>,
    error: Option<String>,
    dll: bool,
}

pub fn inspect(dir: &Path) -> Result<Runtime> {
    let ini = dir.join("php.ini");
    probe(dir, ini.exists().then_some(ini.as_path()))
}

pub fn scan(root: &Path) -> Result<(Vec<Installed>, String)> {
    let mut entries = vec![];
    for entry in fs::read_dir(root.join("php"))? {
        let id = entry?.file_name().to_string_lossy().into_owned();
        let Ok(path) = target(root, &id) else {
            continue;
        };
        let (runtime, error) = match inspect(&path) {
            Ok(info) => (Some(info), None),
            Err(e) => (None, Some(format!("{e:#}"))),
        };
        let dll = runtime
            .as_ref()
            .is_some_and(|r| find_dll(&path, r).is_some());
        entries.push(Installed {
            id,
            path,
            runtime,
            error,
            dll,
        });
    }
    entries
        .sort_by_key(|e| std::cmp::Reverse(e.runtime.as_ref().and_then(|r| version(&r.version))));
    let file = root.join("bin/active.txt");
    let mut active = fs::read_to_string(&file)
        .unwrap_or_default()
        .trim()
        .to_owned();
    if !entries.iter().any(|i| i.id == active) {
        active.clear();
        if let Some(first) = entries.iter().find(|i| i.runtime.is_some()) {
            activate(root, &first.id)?;
            active = first.id.clone();
        }
    }
    Ok((entries, active))
}

pub fn activate(root: &Path, id: &str) -> Result<()> {
    activate_with(root, id, || Ok(()))
}

pub fn activate_with(root: &Path, id: &str, sync: impl FnOnce() -> Result<()>) -> Result<()> {
    let dir = target(root, id)?;
    let ini = init_ini(&dir)?;
    probe(&dir, Some(&ini))?;
    // Stage the selection before UAC. A refused or failed update must not switch the CLI.
    let path = root.join("bin/active.txt");
    let pending = staged_write(&path, id.as_bytes())?;
    sync()?;
    pending
        .persist(path)
        .context("无法保存版本选择，请刷新并检查系统 PATH")?;
    Ok(())
}

fn xdebug_line(line: &str) -> bool {
    let Some((key, value)) = line.trim().trim_start_matches(';').trim().split_once('=') else {
        return false;
    };
    if !matches!(
        key.trim().to_ascii_lowercase().as_str(),
        "zend_extension" | "zend_extension_ts" | "extension"
    ) {
        return false;
    }
    let name = value
        .split(';')
        .next()
        .unwrap()
        .trim()
        .trim_matches(['\'', '"'])
        .rsplit(['/', '\\'])
        .next()
        .unwrap()
        .to_ascii_lowercase();
    let name = name.strip_prefix("php_").unwrap_or(&name);
    matches!(name, "xdebug" | "xdebug.dll")
        || (name.starts_with("xdebug-") && name.ends_with(".dll"))
}

fn find_dll(dir: &Path, rt: &Runtime) -> Option<String> {
    let branch = rt.version.rsplit_once('.')?.0;
    let mut files = vec![];
    for sub in ["ext", "zend_ext", ""] {
        for entry in fs::read_dir(dir.join(sub)).into_iter().flatten().flatten() {
            let file = entry.file_name().to_string_lossy().to_string();
            let name = file.to_ascii_lowercase();
            if !file
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
                || !name.ends_with(".dll")
            {
                continue;
            }
            if matches!(name.as_str(), "php_xdebug.dll" | "xdebug.dll")
                || (name.starts_with("php_xdebug-")
                    && name.contains(&format!("-{branch}-"))
                    && name.contains("-ts-") == rt.ts
                    && (name.contains("x86_64") || name.contains("x64")) == (rt.bits == 64))
            {
                files.push(if sub.is_empty() {
                    file
                } else {
                    format!("{sub}/{file}")
                });
            }
        }
    }
    files.into_iter().next()
}

const MARKER: &str = "; PHP Switch: ";
fn toggle_text(original: &str, enable: bool, dll: Option<&str>) -> Result<String> {
    let mut out = String::new();
    let mut restored = false;
    for line in original.split_inclusive('\n') {
        if enable
            && !restored
            && let Some(old) = line.strip_prefix(MARKER)
            && xdebug_line(old)
        {
            out.push_str(old);
            restored = true;
            continue;
        }
        if !line.trim_start().starts_with(';') && xdebug_line(line) {
            out.push_str(MARKER);
        }
        out.push_str(line);
    }
    if enable && !restored {
        let path = dll.context("未找到匹配的 Xdebug DLL，请从扩展中心下载并放入 ext 目录")?;
        // PHP resolves relative zend_extension paths against extension_dir.
        let path = path
            .strip_prefix("ext/")
            .map(String::from)
            .unwrap_or_else(|| format!("../{path}"));
        out.push_str(&format!("\r\n[PHP]\r\nzend_extension=\"{path}\"\r\n"));
        if !original.lines().any(|l| {
            l.split_once('=')
                .is_some_and(|(key, _)| key.trim().eq_ignore_ascii_case("xdebug.mode"))
        }) {
            out.push_str("xdebug.mode=develop,debug\r\n");
        }
    }
    Ok(out)
}

pub fn xdebug(dir: &Path, enable: bool) -> Result<()> {
    let ini = init_ini(dir)?;
    let rt = inspect(dir)?;
    if rt.xdebug.is_some() == enable {
        return Ok(());
    }
    let original =
        fs::read_to_string(&ini).context("php.ini 不是 UTF-8 编码，请另存为 UTF-8 后再试")?;
    let candidate = toggle_text(&original, enable, find_dll(dir, &rt).as_deref())?;
    let mut test = tempfile::Builder::new()
        .prefix("switch-")
        .suffix(".ini")
        .tempfile_in(dir)?;
    test.write_all(candidate.as_bytes())?;
    test.flush()?;
    let checked = probe(dir, Some(test.path()))?;
    ensure!(
        checked.xdebug.is_some() == enable,
        "Xdebug 验证失败，原配置未修改。请核对 DLL 的 PHP 版本、架构和 TS/NTS，以及 extension_dir。"
    );
    ensure!(
        fs::read_to_string(&ini)? == original,
        "php.ini 已被其他程序修改，请刷新后再试"
    );
    atomic_write(&dir.join("php.ini.switch.bak"), original.as_bytes())?;
    test.persist(ini)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ini_roundtrip() {
        let before = "[xdebug]\r\n Zend_Extension = \"D:\\dir\\php_xdebug-3.4.7-8.2-ts-vs16-x86_64.dll\" ; notes\r\nxdebug.mode=debug\r\nzend_extension=opcache\r\n;zend_extension=xdebug\r\n";
        let off = toggle_text(before, false, None).unwrap();
        assert_eq!(off.matches(MARKER).count(), 1);
        assert_eq!(toggle_text(&off, true, None).unwrap(), before);
    }
    #[test]
    fn no_traversal() {
        assert!(target(Path::new("."), "php8.0.30-../../dir").is_err());
        assert!(version("8.1.3.4").is_none());
    }
    #[test]
    fn preserves_mode() {
        let ini = toggle_text("xdebug.mode = profile\n", true, Some("ext/php_xdebug.dll")).unwrap();
        assert_eq!(ini.matches("xdebug.mode").count(), 1);
        assert!(ini.contains("profile"));
    }
    #[test]
    #[ignore = "requires prepared PHP and CLI executables"]
    fn local_runtimes() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path().join("PHP Switch test");
        fs::create_dir_all(root.join("bin"))?;
        let cli = root.join("bin/php.exe");
        fs::copy("bin/php.exe", &cli)?;
        for ver in ["8.0.30", "8.1.33", "8.2.29"] {
            let id = format!("php{ver}");
            let src = Path::new("php").join(&id);
            let dir = root.join("php").join(&id);
            for sub in ["", "ext", "zend_ext"] {
                fs::create_dir_all(dir.join(sub))?;
                for file in fs::read_dir(src.join(sub))? {
                    let file = file?;
                    if file.file_type()?.is_file() {
                        fs::copy(file.path(), dir.join(sub).join(file.file_name()))?;
                    }
                }
            }
            if ver == "8.1.33" {
                assert!(activate_with(&root, &id, || anyhow::bail!("UAC cancelled")).is_err());
                assert_eq!(
                    fs::read_to_string(root.join("bin/active.txt"))?,
                    "php8.0.30"
                );
            }
            activate(&root, &id)?;
            assert_eq!(inspect(&dir)?.version, ver);
            for on in [true, false, true, false] {
                xdebug(&dir, on)?;
                let out = Command::new(&cli)
                    .args([
                        "-r",
                        r#"echo PHP_VERSION, ':', (int)extension_loaded('xdebug'), ':', $argv[1];"#,
                        "a b",
                    ])
                    .output()?;
                assert_eq!(
                    String::from_utf8(out.stdout)?,
                    format!("{ver}:{}:a b", on as u8)
                );
            }
            assert_eq!(
                Command::new(&cli)
                    .args(["-r", "exit(37);"])
                    .status()?
                    .code(),
                Some(37)
            );
        }
        let (items, active) = scan(&root)?;
        assert_eq!(active, "php8.2.29");
        assert_eq!(items.len(), 3);
        Ok(())
    }
}
