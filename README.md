# Discord-phoenix-proxy

给 Discord 官方 Rust 新客户端 **Phoenix** 用的进程级代理启动器。

一个 exe + 一个配置文件，双击即用。**不需要** DLL 注入、不需要 Python、不需要 bat，也不修改客户端目录。

## 为什么需要它

Phoenix 是 Discord 用 Rust 重写的新桌面客户端（GPUI 渲染），已经弃用 Electron / Chromium / Node.js。常见的 Discord 代理方案靠 `version.dll` 侧加载去 hook `updater.node` 读取环境变量的行为——Phoenix 里没有这个模块，那类方案全部失效。

Phoenix 自己原生支持代理，入口有两个：

- 命令行参数 `--proxy-server=`（还有 `--proxy-bypass-list`、`--proxy-pac-url`、`--no-proxy-server`）
- 环境变量 `http_proxy` / `https_proxy` / `all_proxy` / `no_proxy`

注意 Phoenix **只在启动时读一次代理设置**（日志里会提示 `no proxy settings watcher; changes apply after a restart`），所以必须由启动器在 spawn 之前设好，运行中改环境变量无效。

本启动器就是做这件事：设好环境变量 + 传 `--proxy-server=`，然后拉起客户端。代理只对这一个进程生效，不需要开 Windows 系统代理。

## 用法

双击 `Discord-phoenix-proxy.exe`。

| 场景 | 行为 |
|---|---|
| Phoenix 未运行 | 带代理环境变量冷启动，脱离控制台 |
| Phoenix 已在运行 | **不重启**（不打断当前会话），只把窗口唤醒置前 |

Phoenix 关闭窗口时会把主窗口**隐藏到系统托盘**（不是最小化），并且会记住这个状态，所以有时看起来像"没启动"。启动器会枚举窗口，把它显示出来并取消最小化。

### 命令行参数

```
Discord-phoenix-proxy.exe --dry-run    # 只解析配置、打印将要执行的命令，不启动进程
Discord-phoenix-proxy.exe --verbose    # 输出诊断信息（等价 -v）
```

诊断信息写在 exe 同目录的 `Discord-phoenix-proxy.log`。

## 配置

配置文件 `phoenix.toml` 放在 exe 同目录。首次运行找不到时会自动生成一份模板。

```toml
proxy = "127.0.0.1:7897"                       # 省略协议时按 http:// 处理
discord_dir = 'D:\Program Files\discord-phoenix'
exe_name = "DiscordDevelopment.exe"
no_proxy = "localhost,127.0.0.1,::1"
```

改完保存即可，**不需要重新编译**。完整示例见 [`phoenix.example.toml`](phoenix.example.toml)。

## 已知边界

- **语音 / 视频是 UDP，HTTP 代理不保证覆盖。** 这是这类方案的通病，要全覆盖需要 TUN 或进程级代理。
- 唤醒窗口时会模拟一次 ALT 按键来解除 Windows 的前台锁定，会把 Discord 窗口抢到前台——这是刻意行为。
- 只支持 Windows（直接调用 Win32 API）。

## 构建

需要 Rust stable + MSVC 工具链（`x86_64-pc-windows-msvc`）。

```powershell
cargo build --release
```

产物在 `target/release/Discord-phoenix-proxy.exe`。图标和版本信息通过 `build.rs` + `app.rc` 用 [`embed-resource`](https://crates.io/crates/embed-resource) 嵌入。

## 图标

图标是一张人物立绘，裁成圆角方形（Windows 11 应用图标形状），各尺寸帧在 `assets/`。

重新生成（需要 Python 3 和 ffmpeg，环境里没有 Pillow，所以 PNG 编解码是手写的）：

```powershell
python tools/make_icon.py <art.jpg> assets
```

`tools/make_icon.py` 负责几何部分（居中裁方、圆角距离场遮罩），缩放和 ICO 打包交给 ffmpeg。打包时必须带 `-c:v png`，否则 256 帧会存成未压缩 BMP，ICO 会从约 89 KB 涨到 285 KB。

## 目录结构

```
src/main.rs          启动器源码（零依赖，Win32 API 直接 FFI 声明）
build.rs, app.rc     嵌入图标与版本信息
assets/              图标源文件与 phoenix-proxy.ico
tools/make_icon.py   图标生成
tools/png_io.py      手写 PNG 编解码
phoenix.example.toml 配置示例
```

## 许可

[MIT](LICENSE)

## 致谢

早期版本基于 [Latias94/discord-proxy](https://github.com/Latias94/discord-proxy)（MIT OR Apache-2.0）。当前版本是独立的零依赖重写，仓库里的旧方案历史保留在 `legacy-v0.2.1` 分支。
