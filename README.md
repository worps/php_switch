# PHP Switch

**简体中文** · [English](README.en.md) · [Apache-2.0](LICENSE)

PHP Switch 是一款 Windows x64 桌面工具，适合在多个项目间切换 PHP 版本。默认使用专用终端，不改系统 `PATH`。切换后，在同一个终端里再次执行 `php` 就会使用新版本。

![PHP Switch 版本管理界面，示例中展示了三个 PHP 版本和各自的 Xdebug 开关](docs/versions.png)

*截图使用示例数据。源码仓库不附带 PHP、Xdebug 或预编译的程序。*

## 从源码运行

需要 Windows x64、[WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/) 和可写的项目目录。运行 PHP 还需要对应架构的 Visual C++ 运行库，在线下载使用 Windows 自带的 `curl.exe`。

1. 安装支持 2024 edition 的 [Rust 稳定版](https://rustup.rs/)，确保当前终端的 `PATH` 能找到 `cargo` 和 `rustc`。
2. 推荐使用 MSVC 工具链。通过 Visual Studio Installer 安装“使用 C++ 的桌面开发”工作负载和 Windows SDK。
3. 在项目根目录打开 PowerShell，编译并启动程序。

```powershell
powershell.exe -NoProfile -ExecutionPolicy RemoteSigned -File .\tools\build.ps1 -Test
.\php-switch.exe
```

[构建脚本](tools/build.ps1) 使用 `Cargo.lock` 中的依赖版本，将桌面程序放到根目录，将命令行启动器放到 `bin\php.exe`。`-Test` 会运行单元测试和隐藏窗口的桌面自检。界面已内嵌，构建和运行均无需 Node.js 或 Web 服务器。

使用 GNU 工具链时，请将 MinGW binutils 加入 `PATH`，并保留脚本复制到程序旁边的 `WebView2Loader.dll`。

## 第一次切换 PHP

1. 打开 **下载 PHP**，在 **正式发布** 中按版本、架构（x64 / x86）和线程安全类型（TS / NTS）筛选，点击 **安装**。
2. 在 **版本管理** 中找到目标版本并点击 **切换**。标为 **使用中** 的版本已生效。
3. 点击 **打开终端**，在弹出的命令提示符中检查版本、配置和已加载的扩展。

```bat
php -v
php --ini
php -m
```

已有 PHP 时，可以把完整的 Windows 发行包解压到 `php` 下的独立目录，例如 `php\php8.3.28-nts-x64\php.exe`，然后刷新版本列表。扫描会执行目录里的 `php.exe` 并加载其配置，请只使用可信的 PHP 和扩展。

下载列表支持 PHP 7.4 及以上的正式版 Windows ZIP。正式发布包会核对官方 SHA-256。**历史归档** 缺少该校验，需要额外确认。安装会验证版本、架构和线程安全类型，并保留已有的同名目录。

## 切换会影响哪些程序？

| 使用方式 | 生效范围 | 如何验证 |
| --- | --- | --- |
| 专用终端（默认） | `bin\php.exe` 每次运行都读取 `bin\active.txt`，已打开的专用终端也能跟随切换 | 在专用终端运行 `php -v`，或在项目根目录运行 `.\bin\php.exe -v` |
| 系统默认（可选） | **环境设置 → 设为系统默认** 将所选 PHP 的实际目录放在系统 `PATH` 首位，影响所有用户 | 重新打开外部终端或 IDE，运行 `where.exe php` 并检查首项，再运行 `php -v` |

修改系统 `PATH` 需要管理员授权。仅在其他用户无法随意修改安装目录时启用。若提示待同步，选择 **同步 PATH**。移动或删除程序前，先在 **环境设置** 中点击 **移除 PATH**。

切换不会重启现有 PHP 进程，也不会改写 Apache 模块、FastCGI 服务或 IDE 中指定的解释器路径。关闭窗口后程序留在系统托盘，右键可退出。退出后保留当前选择。

## 扩展与 Xdebug

- 每个版本使用独立的 `php.ini`。点击 **php.ini** 可以编辑配置。首次使用时若缺少配置，程序会优先从 `php.ini-development` 创建。
- 在 **扩展中心** 查看已加载的扩展，打开对应下载页。普通扩展需手动安装 DLL 并在该版本的 `php.ini` 中启用。
- 从 [Xdebug](https://xdebug.org/download) 下载匹配 PHP 版本、架构和 TS / NTS 的 DLL，放进该版本的 `ext` 目录，然后刷新并打开 Xdebug 开关。程序会先试运行新配置，通过后将旧配置备份为 `php.ini.switch.bak`。运行 `php --ri xdebug` 可验证加载结果。

## 开发与测试

只运行常规测试可执行 `cargo test --release --locked`。以下集成测试依赖本地环境或网络，默认跳过。

| 测试命令 | 前提 |
| --- | --- |
| `cargo test --release --locked local_runtimes -- --ignored` | 已构建启动器，并准备好 PHP 8.0.30、8.1.33、8.2.29 及匹配的 Xdebug |
| `cargo test --release --locked local_terminal -- --ignored` | 已在程序中选定可运行的 PHP |
| `cargo test --release --locked official_install -- --ignored` | 能访问 PHP 官方站点，且正式发布列表仍提供 PHP 8.2 NTS x64 |

[本地导入脚本](tools/prepare-local.ps1) 可通过 `-Source` 指定 Wamp 的 PHP 父目录，用 `-Versions` 选择要复制的版本。脚本保留源目录，目标目录已存在时会停止。

## 许可证

PHP Switch 的原创代码和文档采用 [Apache License 2.0](LICENSE)。界面和应用图标使用 [Lucide](https://lucide.dev/license) 及源自 Feather 的图标，保留 [ISC 和 MIT 许可声明](ui/LICENSE-lucide.txt)。

Rust 依赖和 WebView2 适用各自的许可。另行安装或分发 [PHP](https://www.php.net/license/) 和 [Xdebug](https://xdebug.org/license) 时，请保留相应版本的许可和致谢声明。
