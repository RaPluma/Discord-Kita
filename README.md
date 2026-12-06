# Discord Kita

启动一个带代理的Discord进程。

一个 exe + 一个配置文件。不注入任何文件，不改快捷方式，不动客户端目录。

Electron 版和新的 Rust 版客户端都能用：两者都支持 `--proxy-server=` 这个命令行参数（名字源自 Chromium；Electron 版由 Chromium 实现，Rust 版是自研网络栈实现的同名参数）。代理只对 Discord 这一个进程生效，不需要开 Windows 系统代理。

### 开始使用

1. 下载 Release 里的 `Discord-Kita.exe` 和 `config.example.toml`，放到**任意目录**
2. 把 `config.example.toml` 改名为 `config.toml`
3. 改好里面的 `proxy` 和 `discord_dir`
4. 双击 `Discord-Kita.exe`

| 情况 | 行为 |
|---|---|
| Discord 没在运行 | 带 `--proxy-server=` 和代理环境变量冷启动 |
| Discord 已经在运行 | **不重启**，只把窗口显示出来并置前 |

**要让代理生效，必须先完全退出 Discord 再用启动器启动。** 已经在运行时启动器不会重启它，也就不会带上代理参数。

Discord 关闭窗口时会把窗口隐藏到系统托盘（不是最小化），所以有时看起来像没启动，启动器会把它重新显示出来。

#### 配置

```toml
proxy = "127.0.0.1:7897"
discord_dir = '%LOCALAPPDATA%\Discord'
exe_name = "Discord.exe"
no_proxy = "localhost,127.0.0.1,::1"
```

| 键 | 必填 | 默认值 | 说明 |
|---|---|---|---|
| `proxy` | 是 | — | 代理地址，省略协议时按 `http://` 处理 |
| `discord_dir` | 是 | — | Discord 安装目录，支持 `%LOCALAPPDATA%` 这类环境变量 |
| `exe_name` | 否 | `Discord.exe` | 要启动的可执行文件名 |
| `no_proxy` | 否 | `localhost,127.0.0.1,::1` | 不走代理的地址 |

`discord_dir` 里必须有 `exe_name` 指定的文件，否则启动器会报错。Electron 版装在 `%LOCALAPPDATA%\Discord`，可执行文件是 `Discord.exe`；Canary / PTB 和新的 Rust 版按实际安装位置填（Rust 版开发版常见为 `DiscordDevelopment.exe`）。

改完保存即可，不需要重新编译。找不到 `config.toml` 时启动器会生成一份模板，并提示改好后再运行。

#### 代理格式

```
http://127.0.0.1:7897
socks5://127.0.0.1:1080
127.0.0.1:7897
```

省略协议时按 `http://` 处理，其余写法原样传给 Discord。带账号密码的代理本项目不做本地协议转换，而 Chromium（Electron 版）不支持在 `--proxy-server=` 里写账号密码——需要认证的话，先用 gost 之类的工具在本地转成免密代理。

### 开机启动

你可以按下 `Win+R` 输入 `shell:startup` 回车，按住 `Alt` 键拖动 `Discord-Kita.exe` 到此目录中实现开机启动。

### 调试

```
Discord-Kita.exe --dry-run    # 只解析配置，不启动进程
Discord-Kita.exe --verbose    # 输出诊断信息
```

两个参数都会把诊断信息写到 exe 同目录的 `Discord-Kita.log`；不带参数运行时不写日志。

### 已知边界

- 语音 / 视频是 UDP，HTTP 代理不保证覆盖。
- Discord 自动更新后自己重启时不会带上代理参数，需要重新用启动器启动。
- 唤醒窗口时会模拟一次 ALT 按键解除 Windows 前台锁定，会把 Discord 窗口抢到前台（刻意行为）。
- 找不到窗口时会弹提示（已在运行等 5 秒，冷启动等 30 秒），这时点系统托盘里的 Discord 图标即可。
- 仅支持 Windows。

### 构建

需要 Rust stable + MSVC 工具链（`x86_64-pc-windows-msvc`）。

```powershell
cargo build --release
```

图标和版本信息通过 `build.rs` + `app.rc` 用 [`embed-resource`](https://crates.io/crates/embed-resource) 嵌入；图标生成脚本见 `tools/make_icon.py`。

### 许可

[MIT](LICENSE)
