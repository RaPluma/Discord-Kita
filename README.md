# Discord Kita

启动一个带代理的Discord进程。

一个 exe + 一个配置文件。

Electron 版和新的 Rust 版客户端都能用：两者都支持 `--proxy-server=` 这个命令行参数（名字源自 Chromium，Electron 版由 Chromium 实现，Rust 版是自研网络栈实现的同名参数），所以不需要复制 `version.dll`、不需要改快捷方式、也不修改客户端目录。

### 开始使用

下载 Release 后，把 `Discord-Kita.exe` 和 `config.example.toml` 放到**任意目录**，把后者改名为 `config.toml`，修改里面的代理地址和 Discord 目录，然后启动 `Discord-Kita.exe`。

- Discord 未运行：带代理参数冷启动
- Discord 已在运行：**不重启**，只把窗口唤醒置前（Discord 关闭窗口时会隐藏到系统托盘并记住这个状态）

#### 配置例子

```toml
proxy = "127.0.0.1:7897"
discord_dir = '%LOCALAPPDATA%\Discord'
exe_name = "Discord.exe"
no_proxy = "localhost,127.0.0.1,::1"
```

`discord_dir` 指向安装目录，目录里要有 `exe_name` 指定的文件。Electron 版装在 `%LOCALAPPDATA%\Discord`（可用环境变量），`exe_name` 是 `Discord.exe`；其他版本按实际目录和文件名填。改完保存即可，不需要重新编译；首次运行找不到配置文件时会自动生成一份模板。

#### 代理格式例子

```
http://127.0.0.1:7897
socks5://127.0.0.1:1080
127.0.0.1:7897
```

省略协议时按 `http://` 处理，其余写法原样传给 Discord。本项目不做本地协议转换，带账号密码的代理是否可用取决于客户端自身。

### 开机启动

你可以按下 `Win+R` 输入 `shell:startup` 回车，按住 `Alt` 键拖动 `Discord-Kita.exe` 到此目录中实现开机启动。

### 调试

```
Discord-Kita.exe --dry-run    # 只解析配置，不启动进程
Discord-Kita.exe --verbose    # 输出诊断信息
```

诊断信息写在 exe 同目录的 `Discord-Kita.log`。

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
