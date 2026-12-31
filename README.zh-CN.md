# PHP Switch

[English](README.md) · **简体中文** · [v1.0.1 发行说明](docs/releases/v1.0.1.md#简体中文) · [Apache-2.0](LICENSE)

**一键安装 PHP，切换版本不用重开终端。**

先用 PHP 8.2 跑一遍测试，点一下 **切换**，再在同一个专用终端里用 PHP 8.4 重跑。每个版本都有独立的配置，默认不改系统 `PATH`。

- **多版本共存。** 支持 PHP 7.4 及以上的 Windows 发行包。选好正式版，点击一次 **安装**，程序就会自动下载、校验并解压到独立目录。
- **常用扩展自动启用。** 创建 `php.ini` 时，程序会按发行包实际提供的 DLL 和配置模板，启用 cURL、mbstring、OpenSSL 等常用扩展。
- **按版本开关 Xdebug。** 一键直达 PECL 扩展下载页。放好匹配的 Xdebug DLL 后，每个 PHP 版本都能单独开启或关闭调试。
- **小巧免安装。** v1.0.1 Windows x64 便携包仅 **1.07 MB**，解压即用，PHP 版本按需下载。

![PHP Switch 版本管理界面，展示三个 PHP 版本和各自的 Xdebug 开关](docs/versions.png)

*截图中的 PHP 版本为演示数据。*

## 快速上手

1. 如果使用[便携包](https://github.com/worps/php_switch/releases)（`php-switch-1.0.1-windows-x64.zip`），将它完整解压到可信、可写的目录，保留 `bin\php.exe` 的位置，运行 `php-switch.exe`。如果下载的是源码，请先[从源码构建](#从源码构建)。
2. 打开 **下载 PHP**，选择版本、架构（x64 / x86）和线程安全类型（TS / NTS），点击 **安装**。
3. 回到 **版本管理**，点击目标版本旁的 **切换**。标为 **使用中** 的版本已生效。
4. 点击 **打开终端**，运行下面的命令。再切换一次版本，在原窗口执行 `php -v` 即可看到变化。

```bat
php -v
php --ini
php -m
```

**运行环境**

需要 Windows x64、[WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/) 和与所选 PHP 架构匹配的 Visual C++ 运行库。在线下载使用 Windows 自带的 `curl.exe`。便携版无需安装 Rust、Node.js 或 Web 服务器。PHP 和 Xdebug 另行下载。

### 已经装了 PHP？

将每个完整的 Windows 发行包分别放到 `php` 下的独立目录，例如 `php\php8.3.28-nts-x64\php.exe`，然后刷新版本列表。扫描会执行目录里的 `php.exe` 并加载其配置，请只使用可信的 PHP 和扩展。

### 正式发布与历史归档

正式发布包会核对官方 SHA-256。**历史归档** 缺少该校验，需要额外确认。安装会验证 PHP 版本、架构和线程安全类型，不会覆盖已有的同名目录。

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

## 从源码构建

1. 安装支持 2024 edition 的 [Rust 稳定版](https://rustup.rs/)，确保当前终端的 `PATH` 能找到 `cargo` 和 `rustc`。
2. 推荐使用 MSVC 工具链。通过 Visual Studio Installer 安装“使用 C++ 的桌面开发”工作负载和 Windows SDK。
3. 在项目根目录打开 PowerShell，编译并启动程序。

```powershell
powershell.exe -NoProfile -ExecutionPolicy RemoteSigned -File .\tools\build.ps1 -Test
.\php-switch.exe
```

[构建脚本](tools/build.ps1) 使用 `Cargo.lock` 中的依赖版本，将桌面程序放到根目录，将命令行启动器放到 `bin\php.exe`。`-Test` 会运行单元测试和隐藏窗口的桌面自检。界面已内嵌，构建和运行均无需 Node.js 或 Web 服务器。

使用 GNU 工具链时，请将 MinGW binutils 加入 `PATH`，并保留脚本复制到程序旁边的 `WebView2Loader.dll`。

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
