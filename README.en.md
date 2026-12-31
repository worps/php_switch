# PHP Switch

[简体中文](README.md) · **English** · [Apache-2.0](LICENSE)

PHP Switch is a Windows x64 desktop app for working on projects that need different PHP versions. By default, it leaves the system `PATH` alone. Switch versions in the app and the next `php` command in the same dedicated terminal will use your selection.

![PHP Switch showing three example PHP installations and their individual Xdebug switches](docs/versions.png)

*The screenshot uses sample data. The source repository contains no PHP runtimes, Xdebug binaries or prebuilt application. The desktop interface is in Simplified Chinese.*

## Build and run

Use a writable project directory on Windows x64 with the [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/) installed. PHP needs the Visual C++ runtime for its architecture. Online downloads use the `curl.exe` supplied with Windows.

1. Install [stable Rust](https://rustup.rs/) with support for the 2024 edition. Make sure your terminal can find `cargo` and `rustc` on `PATH`.
2. For the recommended MSVC toolchain, install **Desktop development with C++** and the Windows SDK through Visual Studio Installer.
3. Open PowerShell in the project root, build the app and start it.

```powershell
powershell.exe -NoProfile -ExecutionPolicy RemoteSigned -File .\tools\build.ps1 -Test
.\php-switch.exe
```

The [build script](tools/build.ps1) uses the dependency versions in `Cargo.lock`. It places the desktop app in the project root and the CLI launcher in `bin\php.exe`. The `-Test` flag runs the unit tests and a desktop self-test in a hidden window. The UI is embedded, so building and running the app require neither Node.js nor a web server.

For a GNU build, add MinGW binutils to `PATH` and keep the `WebView2Loader.dll` copied by the script next to the desktop app.

## Switch PHP versions

1. Open **下载 PHP** (Download PHP). Under **正式发布** (Releases), filter by version, architecture (x64 or x86) and thread safety (TS or NTS), then click **安装** (Install).
2. In **版本管理** (Versions), click **切换** (Switch) next to the version you want. **使用中** marks the active version.
3. Click **打开终端** (Open terminal). In the new Command Prompt, check the PHP version, configuration and loaded extensions.

```bat
php -v
php --ini
php -m
```

To use an existing PHP build, extract its complete Windows distribution into a separate folder under `php`, such as `php\php8.3.28-nts-x64\php.exe`. Refresh the version list. Scanning runs each `php.exe` and loads its configuration, so use only trusted PHP builds and extensions.

The catalog lists stable Windows ZIPs for PHP 7.4 and later. PHP Switch checks the official SHA-256 digest for current releases. **历史归档** (Archives) requires extra confirmation because the catalog lacks those digests. Installation checks the version, architecture and thread safety and leaves existing directories intact.

## What changes when you switch?

| Mode | Scope | Verify |
| --- | --- | --- |
| Dedicated terminal (default) | `bin\php.exe` reads `bin\active.txt` on every invocation. Existing dedicated terminals pick up your next selection. | Run `php -v` in the dedicated terminal or `.\bin\php.exe -v` in the project root. |
| Windows default (optional) | **环境设置 → 设为系统默认** (Settings → Set as system default) puts the selected PHP directory first on the system `PATH` for all users. | Reopen your external terminal or IDE. Check the first result of `where.exe php` and run `php -v`. |

Changing the system `PATH` requires administrator approval. Enable it only in a directory that untrusted users cannot modify. If the app reports a pending change, choose **同步 PATH** (Sync PATH). Before moving or removing the app, select **环境设置 → 移除 PATH** (Settings → Remove from PATH).

Switching leaves running PHP processes, Apache modules, FastCGI services and explicitly configured IDE interpreters untouched. Closing the window hides it in the system tray. Right-click the tray icon to quit. The selection persists after exit.

## Extensions and Xdebug

- Each version has its own `php.ini`. Click **php.ini** to edit it. If the file is missing, the app creates one using `php.ini-development` when available.
- **扩展中心** (Extensions) lists loaded extensions and links to download pages. Install other extension DLLs manually and enable them in the corresponding `php.ini`.
- Download an [Xdebug](https://xdebug.org/download) DLL matching your PHP version, architecture and TS / NTS build. Place it in that version's `ext` folder, refresh the list and turn on Xdebug. The app tests the configuration before replacing it and saves the previous file as `php.ini.switch.bak`. Run `php --ri xdebug` to verify.

## Development and testing

Run `cargo test --release --locked` for the standard suite. The following integration tests require extra setup and are skipped by default.

| Command | Prerequisites |
| --- | --- |
| `cargo test --release --locked local_runtimes -- --ignored` | Built CLI launcher, PHP 8.0.30, 8.1.33 and 8.2.29, and matching Xdebug DLLs |
| `cargo test --release --locked local_terminal -- --ignored` | A working PHP installation selected in the app |
| `cargo test --release --locked official_install -- --ignored` | Internet access and a PHP 8.2 NTS x64 build in the current official release catalog |

The [local import script](tools/prepare-local.ps1) accepts a Wamp PHP parent directory via `-Source` and a list of versions via `-Versions`. It copies the selected versions, leaves the source untouched and stops if a destination already exists.

## License

The original PHP Switch code and documentation are licensed under the [Apache License 2.0](LICENSE). The app and interface use [Lucide](https://lucide.dev/license) icons, including designs derived from Feather. See the [ISC and MIT notices](ui/LICENSE-lucide.txt).

Rust dependencies and WebView2 retain their own licenses. When installing or redistributing [PHP](https://www.php.net/license/) or [Xdebug](https://xdebug.org/license) separately, retain the license and acknowledgments for the versions you use.
