# Discord-phoenix-proxy

快速启动一个带代理的 Discord Phoenix 进程。

Phoenix 是 Discord 全客户端 Rust 重写计划的代号（桌面端弃用 Electron / Chromium / Node.js，改用 GPUI 渲染）。常见的 Discord 代理方案要复制 `version.dll` 靠侧加载去 hook `updater.node`——Phoenix 里没有这个模块。本项目直接用 Phoenix 原生的 `--proxy-server=` 参数和环境变量启动，**无需复制 version.dll、无需修改快捷方式、不修改客户端目录**。

一个 exe + 一个配置文件。

### 开始使用

下载 Release 后，把 `Discord-phoenix-proxy.exe` 和 `phoenix.example.toml` 放到**任意目录**，把后者改名为 `phoenix.toml`，修改里面的代理地址和 Discord 目录，然后启动 `Discord-phoenix-proxy.exe`。

- Phoenix 未运行：带代理参数冷启动
- Phoenix 已在运行：**不重启**，只把窗口唤醒置前（Phoenix 关闭窗口时会隐藏到系统托盘并记住这个状态）

#### 配置例子

```toml
proxy = "127.0.0.1:7897"
discord_dir = 'D:\Program Files\discord-phoenix'
exe_name = "DiscordDevelopment.exe"
no_proxy = "localhost,127.0.0.1,::1"
```

改完保存即可，不需要重新编译。首次运行找不到配置文件时会自动生成一份模板。

#### 代理格式例子

```
http://127.0.0.1:7897
socks5://127.0.0.1:1080
127.0.0.1:7897
```

省略协议时按 `http://` 处理，其余写法原样传给 Phoenix。本项目不做本地协议转换，带账号密码的代理是否可用取决于 Phoenix 自身。

### 开机启动

你可以按下 `Win+R` 输入 `shell:startup` 回车，按住 `Alt` 键拖动 `Discord-phoenix-proxy.exe` 到此目录中实现开机启动。

### 调试

```
Discord-phoenix-proxy.exe --dry-run    # 只解析配置，不启动进程
Discord-phoenix-proxy.exe --verbose    # 输出诊断信息
```

诊断信息写在 exe 同目录的 `Discord-phoenix-proxy.log`。

### 已知边界

- 语音 / 视频是 UDP，HTTP 代理不保证覆盖。
- 唤醒窗口时会模拟一次 ALT 按键解除 Windows 前台锁定，会把 Discord 窗口抢到前台（刻意行为）。
- 仅支持 Windows。

### 构建

需要 Rust stable + MSVC 工具链（`x86_64-pc-windows-msvc`）。

```powershell
cargo build --release
```

图标和版本信息通过 `build.rs` + `app.rc` 用 [`embed-resource`](https://crates.io/crates/embed-resource) 嵌入；图标生成脚本见 `tools/make_icon.py`。

### 许可

[MIT](LICENSE)
