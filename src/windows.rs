use crate::php;
use anyhow::{Context, Result, bail, ensure};
use std::{
    env, io, mem,
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::{ERROR_CANCELLED, WAIT_OBJECT_0, WAIT_TIMEOUT},
    System::Threading::*,
    UI::{Shell::*, WindowsAndMessaging::*},
};
use winreg::{RegKey, enums::*, types::ToRegValue};

const ENV_KEY: &str = r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub fn restore_existing(title: &str) -> bool {
    unsafe {
        let hwnd = FindWindowW(std::ptr::null(), wide(title).as_ptr());
        if hwnd.is_null() {
            return false;
        }
        ShowWindowAsync(hwnd, SW_RESTORE);
        SetForegroundWindow(hwnd);
        true
    }
}

pub fn alert(text: &str) {
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(text).as_ptr(),
            wide("PHP Switch").as_ptr(),
            MB_ICONERROR,
        );
    }
}

fn normalized(candidate: &str) -> String {
    candidate
        .trim()
        .trim_matches('"')
        .trim_end_matches(['\\', '/'])
        .replace('/', "\\")
        .to_ascii_lowercase()
}

// Only the old launcher and direct phpX.Y.Z children of this installation belong to us.
fn managed(root: &Path, entry: &str) -> bool {
    let value = normalized(entry);
    if value == normalized(&root.join("bin").to_string_lossy()) {
        return true;
    }
    let Some((parent, id)) = value.rsplit_once('\\') else {
        return false;
    };
    parent == normalized(&root.join("php").to_string_lossy()) && php::valid_id(id)
}

pub struct PathStatus {
    pub entries: Vec<String>,
    pub synced: bool,
}

fn check_path(path: &str, root: &Path, id: &str) -> PathStatus {
    let entries: Vec<String> = path
        .split(';')
        .filter(|s| managed(root, s))
        .map(str::to_owned)
        .collect();
    let synced = entries.len() == 1
        && php::valid_id(id)
        && normalized(path.split(';').next().unwrap_or_default())
            == normalized(&root.join("php").join(id).to_string_lossy());
    PathStatus { entries, synced }
}

pub fn status(root: &Path, id: &str) -> Result<PathStatus> {
    let key = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(ENV_KEY)?;
    let path: String = key.get_value("Path")?;
    Ok(check_path(&path, root, id))
}

fn edit_path(path: &str, root: &Path, wanted: Option<&str>) -> String {
    if path.is_empty() {
        return wanted.unwrap_or_default().to_owned();
    }
    let mut dirs: Vec<_> = path
        .split(';')
        .filter(|item| !managed(root, item))
        .collect();
    if let Some(dir) = wanted {
        dirs.insert(0, dir);
    }
    dirs.join(";")
}

fn write_path(key: &RegKey, root: &Path, id: Option<&str>) -> Result<bool> {
    let dir = id.map(|name| php::target(root, name)).transpose()?;
    let wanted = dir
        .as_deref()
        .map(|p| p.to_str().context("无效的程序路径"))
        .transpose()?;
    ensure!(
        !wanted.is_some_and(|s| s.contains([';', '%'])),
        "系统 PATH 不能包含该路径"
    );
    let old = key.get_raw_value("Path")?;
    ensure!(
        matches!(old.vtype, REG_EXPAND_SZ | REG_SZ),
        "意外的 PATH 类型"
    );
    let path: String = winreg::types::FromRegValue::from_reg_value(&old)?;
    let edited = edit_path(&path, root, wanted);
    if edited == path {
        return Ok(false);
    }
    ensure!(edited.encode_utf16().count() < 32767, "系统 PATH 过长");
    let mut value = edited.to_reg_value();
    value.vtype = old.vtype.clone();
    ensure!(
        key.get_raw_value("Path")? == old,
        "PATH 已被其他程序修改，请重试"
    );
    key.set_raw_value("Path", &value)?;
    ensure!(
        key.get_raw_value("Path")? == value,
        "系统 PATH 回读校验失败"
    );
    Ok(true)
}

// The elevated helper validates the ID and derives the path. It never executes PHP.
pub fn change(root: &Path, id: Option<&str>) -> Result<()> {
    let key = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey_with_flags(ENV_KEY, KEY_QUERY_VALUE | KEY_SET_VALUE)?;
    if !write_path(&key, root, id)? {
        return Ok(());
    }
    unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            0,
            wide("Environment").as_ptr() as isize,
            SMTO_ABORTIFHUNG,
            1000,
            null_mut(),
        );
    }
    Ok(())
}

pub fn sync_path(root: &Path, id: Option<&str>) -> Result<()> {
    let args = match id {
        Some(name) => {
            php::target(root, name)?;
            wide(&format!("--enable-path {name}"))
        }
        None => wide("--disable-path"),
    };
    let program = wide(&env::current_exe()?.to_string_lossy());
    let verb = wide("runas");
    unsafe {
        let mut info: SHELLEXECUTEINFOW = mem::zeroed();
        info.cbSize = mem::size_of_val(&info) as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS;
        info.lpVerb = verb.as_ptr();
        info.lpFile = program.as_ptr();
        info.lpParameters = args.as_ptr();
        if ShellExecuteExW(&mut info) == 0 {
            let err = io::Error::last_os_error();
            if err.raw_os_error() == Some(ERROR_CANCELLED as i32) {
                bail!("已取消管理员授权，版本和系统 PATH 未更改");
            }
            return Err(err).context("未能取得管理员授权");
        }
        ensure!(!info.hProcess.is_null(), "未取得系统 PATH 更新进程");
        let process = OwnedHandle::from_raw_handle(info.hProcess);
        ensure!(
            WaitForSingleObject(process.as_raw_handle(), INFINITE) == WAIT_OBJECT_0,
            "等待更新系统 PATH 失败"
        );
        let mut code = 1;
        ensure!(
            GetExitCodeProcess(process.as_raw_handle(), &mut code) != 0 && code == 0,
            "系统 PATH 更新失败"
        );
    }
    let result = status(root, id.unwrap_or_default())?;
    ensure!(
        if id.is_some() {
            result.synced
        } else {
            result.entries.is_empty()
        },
        "系统 PATH 与目标不一致，请刷新重试"
    );
    Ok(())
}

pub fn open(url: &str) -> Result<()> {
    let ret = unsafe {
        ShellExecuteW(
            null_mut(),
            wide("open").as_ptr(),
            wide(url).as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    ensure!(ret as usize > 32, "无法打开 {url}");
    Ok(())
}

fn terminal_env(root: &Path) -> Result<Vec<u16>> {
    let bin = root.join("bin");
    ensure!(bin.join("php.exe").is_file(), "请先安装 bin\\php.exe");
    let current = env::var_os("PATH").unwrap_or_default();
    let path = env::join_paths(
        std::iter::once(bin)
            .chain(env::split_paths(&current).filter(|p| !managed(root, &p.to_string_lossy()))),
    )?;
    let mut vars: Vec<_> = env::vars_os()
        .filter(|(k, _)| !k.eq_ignore_ascii_case("PATH"))
        .collect();
    vars.push(("Path".into(), path));
    vars.sort_by_cached_key(|(key, _)| key.to_ascii_uppercase());
    let mut block = Vec::new();
    for (key, value) in vars {
        block.extend(key.encode_wide());
        block.push(b'=' as u16);
        block.extend(value.encode_wide());
        block.push(0);
    }
    block.push(0);
    Ok(block)
}

const TERMINAL_CMD: &str = r"cmd.exe /D /K .\bin\php.exe -v";

fn spawn_console(root: &Path, command: &str, show: i32) -> Result<OwnedHandle> {
    let system = PathBuf::from(env::var_os("SystemRoot").context("缺少 SystemRoot")?);
    let cmd = system.join("System32/cmd.exe");
    let exe: Vec<u16> = cmd.as_os_str().encode_wide().chain([0]).collect();
    let cwd: Vec<u16> = root.as_os_str().encode_wide().chain([0]).collect();
    let mut args = wide(command);
    let block = terminal_env(root)?;
    // GUI processes need not have valid stdin/out. Let the new console supply all three.
    let startup = STARTUPINFOW {
        cb: mem::size_of::<STARTUPINFOW>() as u32,
        dwFlags: STARTF_USESHOWWINDOW,
        wShowWindow: show as u16,
        ..Default::default()
    };
    let mut info = PROCESS_INFORMATION::default();
    unsafe {
        if CreateProcessW(
            exe.as_ptr(),
            args.as_mut_ptr(),
            null(),
            null(),
            0,
            CREATE_NEW_CONSOLE | CREATE_UNICODE_ENVIRONMENT,
            block.as_ptr().cast(),
            cwd.as_ptr(),
            &startup,
            &mut info,
        ) == 0
        {
            return Err(io::Error::last_os_error()).context("无法启动命令提示符");
        }
        drop(OwnedHandle::from_raw_handle(info.hThread));
        Ok(OwnedHandle::from_raw_handle(info.hProcess))
    }
}

pub fn terminal(root: &Path) -> Result<()> {
    let child = spawn_console(root, TERMINAL_CMD, SW_SHOWNORMAL)?;
    ensure!(
        unsafe { WaitForSingleObject(child.as_raw_handle(), 350) } == WAIT_TIMEOUT,
        "命令提示符启动后立即退出，请检查系统 CMD 配置"
    );
    Ok(())
}

pub fn extension(name: &str) -> Result<()> {
    let url = match name {
        "xdebug" => "https://xdebug.org/download".to_string(),
        "pecl" => "https://pecl.php.net/packages.php".to_string(),
        "php" => "https://www.php.net/downloads.php?os=windows".to_string(),
        _ if !name.is_empty()
            && name.len() <= 60
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b)) =>
        {
            format!("https://downloads.php.net/~windows/pecl/releases/{name}/")
        }
        _ => bail!("无效的扩展名"),
    };
    open(&url)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn preserves_user_paths() {
        let root = Path::new(r"D:\PHP Switch");
        let old = r"%SystemRoot%\system32;D:\wamp\php;C:\Tools;D:\other\php\php8.1.33;D:\PHP Switch\php\php8.1.33\ext;D:\PHP Switch\php\php-tools;;";
        let wanted = r"D:\PHP Switch\php\php8.2.29";
        let new = edit_path(old, root, Some(wanted));
        assert_eq!(edit_path("", root, Some(wanted)), wanted);
        assert_eq!(edit_path(wanted, root, None), "");
        assert_eq!(new, format!("{wanted};{old}"));
        assert_eq!(edit_path(&new, root, Some(wanted)), new);
        assert_eq!(edit_path(&new, root, None), old);
        assert!(check_path(old, root, "php8.2.29").entries.is_empty());
        assert!(check_path(&new, root, "php8.2.29").synced);
        assert!(!check_path(&new, root, "php8.1.33").synced);
    }

    #[test]
    fn migrates_legacy_and_duplicate_entries() {
        let root = Path::new(r"D:\PHP Switch");
        let old = r#"D:\PHP Switch\bin;C:\Tools;"d:\php switch\PHP\PHP8.1.33\";D:/PHP Switch/php/php8.2.29;D:\PHP Switch\php\php8.2.29-nts-x64"#;
        let wanted = r"D:\PHP Switch\php\php8.2.29";
        let status = check_path(old, root, "php8.2.29");
        assert_eq!(status.entries.len(), 4);
        assert!(!status.synced);
        assert!(!check_path(&format!("C:\\Tools;{wanted}"), root, "php8.2.29").synced);
        assert_eq!(
            edit_path(old, root, Some(wanted)),
            format!(r"{wanted};C:\Tools")
        );
        assert_eq!(edit_path(old, root, None), r"C:\Tools");
    }

    #[test]
    fn registry_switch_and_remove() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path().join("PHP Switch");
        for id in ["php8.1.33", "php8.2.29"] {
            let dir = root.join("php").join(id);
            fs::create_dir_all(&dir)?;
            fs::write(dir.join("php.exe"), [])?;
        }
        // Use a test-only key, never a Windows environment key.
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let name = format!(
            r"Software\PhpSwitchTest-{}",
            tmp.path().file_name().unwrap().to_string_lossy()
        );
        let (key, disposition) = hkcu.create_subkey(&name)?;
        ensure!(
            disposition == REG_CREATED_NEW_KEY,
            "Test key already exists"
        );
        let unrelated = r"%SystemRoot%\system32;C:\Other Tools;;";
        for kind in [REG_EXPAND_SZ, REG_SZ] {
            let mut value = format!(
                r"{}\bin;{}\php\php8.0.30;{unrelated}",
                root.display(),
                root.display()
            )
            .to_reg_value();
            value.vtype = kind.clone();
            key.set_raw_value("Path", &value)?;
            for id in ["php8.1.33", "php8.2.29"] {
                assert!(write_path(&key, &root, Some(id))?);
                assert!(!write_path(&key, &root, Some(id))?);
                assert!(write_path(&key, &root, Some("php9.9.9")).is_err());
                let actual: String = key.get_value("Path")?;
                assert_eq!(actual, format!(r"{}\php\{id};{unrelated}", root.display()));
                assert!(check_path(&actual, &root, id).synced);
                assert_eq!(key.get_raw_value("Path")?.vtype, kind);
            }
            assert!(write_path(&key, &root, None)?);
            assert_eq!(key.get_value::<String, _>("Path")?, unrelated);
        }
        drop(key);
        hkcu.delete_subkey(&name)?;
        Ok(())
    }

    #[test]
    #[ignore = "requires a local PHP selection and CLI launcher"]
    fn local_terminal() -> Result<()> {
        let root = env::current_dir()?;
        let id = fs::read_to_string(root.join("bin/active.txt"))?;
        let version = php::inspect(&php::target(&root, id.trim())?)?.version;
        let tmp = tempfile::tempdir_in(&root)?;
        let dir = tmp.path().file_name().unwrap().to_string_lossy();
        let line = format!(
            r"{TERMINAL_CMD} > {dir}\out.txt 2>&1 & php -v >> {dir}\out.txt 2>&1 & echo done > {dir}\done"
        );
        let cmd = spawn_console(&root, &line, SW_HIDE)?;
        let handle = cmd.as_raw_handle();
        for _ in 0..100 {
            if tmp.path().join("done").exists()
                || unsafe { WaitForSingleObject(handle, 50) } != WAIT_TIMEOUT
            {
                break;
            }
        }
        let alive = unsafe { WaitForSingleObject(handle, 500) } == WAIT_TIMEOUT;
        if alive {
            unsafe {
                TerminateProcess(handle, 0);
                WaitForSingleObject(handle, 3000);
            }
        }
        assert!(alive, "cmd /K did not stay open");
        let output = fs::read_to_string(tmp.path().join("out.txt"))?;
        assert_eq!(
            output.matches(&format!("PHP {version} ")).count(),
            2,
            "{output}"
        );
        Ok(())
    }
}
