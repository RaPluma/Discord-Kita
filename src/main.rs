// Discord Kita: process-level proxy launcher for the Discord desktop client.
//
// Self-contained: no DLL injection, no Python, no helper scripts. It reads a
// config file next to the executable, cold-starts Discord with proxy
// environment variables plus --proxy-server, then reveals the main window
// (Discord hides it into the tray instead of minimizing, and remembers that).

#![windows_subsystem = "windows"]

use std::collections::HashMap;
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

// ---------------------------------------------------------------- Win32 FFI

type Hwnd = isize;
type Handle = isize;

#[repr(C)]
struct ProcessEntry32W {
    dw_size: u32,
    cnt_usage: u32,
    th32_process_id: u32,
    th32_default_heap_id: usize,
    th32_module_id: u32,
    cnt_threads: u32,
    th32_parent_process_id: u32,
    pc_pri_class_base: i32,
    dw_flags: u32,
    sz_exe_file: [u16; 260],
}

const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
const INVALID_HANDLE_VALUE: Handle = -1;
const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x0000_1000;
const DETACHED_PROCESS: u32 = 0x0000_0008;

const SW_SHOW: i32 = 5;
const SW_RESTORE: i32 = 9;
const VK_MENU: u8 = 0x12;
const KEYEVENTF_KEYUP: u32 = 0x0000_0002;

const MB_ICONERROR: u32 = 0x0000_0010;
const MB_ICONINFO: u32 = 0x0000_0040;

#[link(name = "kernel32")]
extern "system" {
    fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> Handle;
    fn Process32FirstW(snapshot: Handle, entry: *mut ProcessEntry32W) -> i32;
    fn Process32NextW(snapshot: Handle, entry: *mut ProcessEntry32W) -> i32;
    fn CloseHandle(handle: Handle) -> i32;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
    fn QueryFullProcessImageNameW(handle: Handle, flags: u32, buf: *mut u16, size: *mut u32) -> i32;
}

#[link(name = "user32")]
extern "system" {
    fn EnumWindows(cb: unsafe extern "system" fn(Hwnd, isize) -> i32, lparam: isize) -> i32;
    fn GetWindowTextW(hwnd: Hwnd, buf: *mut u16, max: i32) -> i32;
    fn GetWindowTextLengthW(hwnd: Hwnd) -> i32;
    fn GetWindowThreadProcessId(hwnd: Hwnd, pid: *mut u32) -> u32;
    fn IsIconic(hwnd: Hwnd) -> i32;
    fn ShowWindow(hwnd: Hwnd, cmd: i32) -> i32;
    fn BringWindowToTop(hwnd: Hwnd) -> i32;
    fn SetForegroundWindow(hwnd: Hwnd) -> i32;
    fn keybd_event(vk: u8, scan: u8, flags: u32, extra: usize);
    fn MessageBoxW(hwnd: Hwnd, text: *const u16, caption: *const u16, flags: u32) -> i32;
}

// ------------------------------------------------------------------- output

/// Diagnostic output for --verbose / --dry-run.
///
/// The binary is a GUI-subsystem app, so it has no console of its own, and a
/// parent console is not reliably capturable when the launcher is started from
/// a redirecting shell. Writing a log file next to the executable is both
/// verifiable and useful when something goes wrong later.
struct Console {
    log: Option<std::fs::File>,
}

impl Console {
    fn attach(enable: bool, log_path: &Path) -> Self {
        if !enable {
            return Console { log: None };
        }
        let log = std::fs::File::create(log_path).ok();
        Console { log }
    }

    fn say(&mut self, msg: &str) {
        if let Some(f) = self.log.as_mut() {
            let _ = writeln!(f, "{msg}");
            let _ = f.flush();
        }
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn message_box(text: &str, caption: &str, flags: u32) {
    let t = wide(text);
    let c = wide(caption);
    unsafe {
        MessageBoxW(0, t.as_ptr(), c.as_ptr(), flags);
    }
}

// -------------------------------------------------------------------- config

const CONFIG_NAME: &str = "config.toml";
const LOG_NAME: &str = "Discord-Kita.log";

const CONFIG_TEMPLATE: &str = r#"# Discord Kita 配置文件
# 修改后保存即可生效，不需要重新编译。

# 代理地址。省略协议时按 http:// 处理，例如 socks5://127.0.0.1:1080
proxy = "127.0.0.1:7897"

# Discord 安装目录，可用 %LOCALAPPDATA% 之类的环境变量
discord_dir = '%LOCALAPPDATA%\Discord'

# 要启动的可执行文件名
exe_name = "Discord.exe"

# 这些地址不走代理
no_proxy = "localhost,127.0.0.1,::1"
"#;

struct Config {
    proxy: String,
    discord_dir: PathBuf,
    exe_name: String,
    no_proxy: String,
}

impl Config {
    fn exe_path(&self) -> PathBuf {
        self.discord_dir.join(&self.exe_name)
    }
}

/// Expand `%VAR%` references so a config can use e.g. `%LOCALAPPDATA%\Discord`.
/// Unknown variables are left as written so the error message stays readable.
fn expand_env(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) => {
                let name = &after[..end];
                match std::env::var(name) {
                    Ok(v) => out.push_str(&v),
                    Err(_) => {
                        out.push('%');
                        out.push_str(name);
                        out.push('%');
                    }
                }
                rest = &after[end + 1..];
            }
            None => {
                out.push_str(&rest[start..]);
                return out;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Minimal `key = value` reader. Supports `#` comments and single or double
/// quoted values; anything more exotic is not needed here.
fn parse_config(text: &str) -> Result<HashMap<String, String>, String> {
    let mut map = HashMap::new();
    for (i, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, value) = line
            .split_once('=')
            .ok_or_else(|| format!("第 {} 行格式错误（缺少 =）：{line}", i + 1))?;
        let key = key.trim().to_lowercase();
        let mut value = value.trim();
        if value.len() >= 2
            && ((value.starts_with('"') && value.ends_with('"'))
                || (value.starts_with('\'') && value.ends_with('\'')))
        {
            value = &value[1..value.len() - 1];
        }
        map.insert(key, value.to_string());
    }
    Ok(map)
}

fn load_config(path: &Path) -> Result<Config, String> {
    if !path.exists() {
        std::fs::write(path, CONFIG_TEMPLATE)
            .map_err(|e| format!("无法创建配置文件 {}: {e}", path.display()))?;
        return Err(format!(
            "已生成默认配置文件：\n{}\n\n请确认里面的代理地址和 Discord 目录，然后重新运行。",
            path.display()
        ));
    }

    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("无法读取配置文件 {}: {e}", path.display()))?;
    let map = parse_config(&text)?;

    let get = |k: &str| -> Result<String, String> {
        map.get(k)
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .ok_or_else(|| format!("配置文件缺少 {k} 项：{}", path.display()))
    };

    let mut proxy = get("proxy")?;
    if !proxy.contains("://") {
        proxy = format!("http://{proxy}");
    }
    let proxy = proxy.trim_end_matches('/').to_string();

    let discord_dir = PathBuf::from(expand_env(&get("discord_dir")?));
    let exe_name = map
        .get("exe_name")
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "DiscordDevelopment.exe".to_string());
    let no_proxy = map
        .get("no_proxy")
        .map(|v| v.trim().to_string())
        .unwrap_or_else(|| "localhost,127.0.0.1,::1".to_string());

    let cfg = Config {
        proxy,
        discord_dir,
        exe_name,
        no_proxy,
    };

    if !cfg.exe_path().exists() {
        return Err(format!("找不到 Discord 可执行文件：\n{}", cfg.exe_path().display()));
    }
    Ok(cfg)
}

// ------------------------------------------------------------ process check

fn process_running(exe_name: &str) -> bool {
    let target = exe_name.to_lowercase();
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return false;
        }
        let mut entry: ProcessEntry32W = std::mem::zeroed();
        entry.dw_size = std::mem::size_of::<ProcessEntry32W>() as u32;

        let mut found = false;
        if Process32FirstW(snapshot, &mut entry) != 0 {
            loop {
                let len = entry
                    .sz_exe_file
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.sz_exe_file.len());
                let name = String::from_utf16_lossy(&entry.sz_exe_file[..len]).to_lowercase();
                if name == target {
                    found = true;
                    break;
                }
                if Process32NextW(snapshot, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snapshot);
        found
    }
}

// -------------------------------------------------------------- window wake

struct EnumCtx {
    exe_lower: String,
    hits: Vec<(Hwnd, String)>,
}

unsafe extern "system" fn enum_windows_cb(hwnd: Hwnd, lparam: isize) -> i32 {
    let ctx = &mut *(lparam as *mut EnumCtx);

    let title_len = GetWindowTextLengthW(hwnd);
    if title_len <= 0 {
        return 1;
    }
    let mut title_buf = vec![0u16; title_len as usize + 1];
    GetWindowTextW(hwnd, title_buf.as_mut_ptr(), title_buf.len() as i32);
    let title = String::from_utf16_lossy(&title_buf)
        .trim_end_matches('\0')
        .to_string();

    let mut pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, &mut pid);
    if pid == 0 {
        return 1;
    }

    let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if handle == 0 {
        return 1;
    }
    let mut path_buf = vec![0u16; 1024];
    let mut size = path_buf.len() as u32;
    let ok = QueryFullProcessImageNameW(handle, 0, path_buf.as_mut_ptr(), &mut size);
    CloseHandle(handle);
    if ok == 0 {
        return 1;
    }

    let path = String::from_utf16_lossy(&path_buf[..size as usize]);
    let name = path.rsplit('\\').next().unwrap_or("").to_lowercase();
    if name == ctx.exe_lower {
        ctx.hits.push((hwnd, title));
    }
    1
}

/// Top-level windows owned by the Discord executable that carry a title.
fn find_windows(exe_name: &str) -> Vec<(Hwnd, String)> {
    let mut ctx = EnumCtx {
        exe_lower: exe_name.to_lowercase(),
        hits: Vec::new(),
    };
    unsafe {
        EnumWindows(enum_windows_cb, &mut ctx as *mut EnumCtx as isize);
    }
    ctx.hits
}

/// Show the window, un-minimize it and pull it to the foreground.
///
/// Discord hides its main window into the tray rather than minimizing it, so
/// SW_SHOW is needed for the hidden case; SW_RESTORE handles the minimized
/// case. The ALT tap releases Windows' foreground lock.
fn reveal_window(hwnd: Hwnd) {
    unsafe {
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        } else {
            ShowWindow(hwnd, SW_SHOW);
            ShowWindow(hwnd, SW_RESTORE);
        }
        BringWindowToTop(hwnd);
        keybd_event(VK_MENU, 0, 0, 0);
        keybd_event(VK_MENU, 0, KEYEVENTF_KEYUP, 0);
        SetForegroundWindow(hwnd);
    }
}

/// Poll until a Discord window appears, then reveal the best candidate.
///
/// Discord owns several top-level windows: the real main window plus hidden
/// helpers and "Default IME" input-method windows. Only the main window is
/// worth revealing, so helpers are filtered out by title.
fn wake_window(exe_name: &str, timeout: Duration, console: &mut Console) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        let hits: Vec<(Hwnd, String)> = find_windows(exe_name)
            .into_iter()
            .filter(|(_, title)| is_main_window(title))
            .collect();

        if let Some((hwnd, title)) = hits
            .iter()
            .find(|(_, t)| t.to_lowercase().contains("discord"))
            .or_else(|| hits.first())
            .cloned()
        {
            reveal_window(hwnd);
            console.say(&format!("[ok] 已显示窗口: {title}"));
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        sleep(Duration::from_millis(300));
    }
}

/// Reject input-method and other system helper windows.
fn is_main_window(title: &str) -> bool {
    let t = title.trim();
    if t.is_empty() {
        return false;
    }
    let lower = t.to_lowercase();
    !lower.starts_with("default ime")
        && !lower.starts_with("microsoft ime")
        && !lower.contains("ime")
        && lower != "msctfime ui"
}

// ------------------------------------------------------------------ launching

fn spawn_discord(cfg: &Config, console: &mut Console) -> Result<(), String> {
    let mut cmd = Command::new(cfg.exe_path());
    cmd.current_dir(&cfg.discord_dir)
        .arg(format!("--proxy-server={}", cfg.proxy))
        .env("http_proxy", &cfg.proxy)
        .env("HTTP_PROXY", &cfg.proxy)
        .env("https_proxy", &cfg.proxy)
        .env("HTTPS_PROXY", &cfg.proxy)
        .env("all_proxy", &cfg.proxy)
        .env("ALL_PROXY", &cfg.proxy)
        .env("no_proxy", &cfg.no_proxy)
        .env("NO_PROXY", &cfg.no_proxy)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        // Detach from the launcher's console so closing a terminal never takes
        // Discord down with it.
        .creation_flags(DETACHED_PROCESS);

    cmd.spawn()
        .map(|_| ())
        .map_err(|e| format!("启动 Discord 失败：{e}"))
        .map(|_| console.say("[ok] Discord 已启动"))
}

// ----------------------------------------------------------------------- main

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let verbose = args.iter().any(|a| a == "--verbose" || a == "-v");
    let dry_run = args.iter().any(|a| a == "--dry-run");

    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."));
    let config_path = exe_dir.join(CONFIG_NAME);
    let log_path = exe_dir.join(LOG_NAME);

    let mut console = Console::attach(verbose || dry_run, &log_path);

    let cfg = match load_config(&config_path) {
        Ok(c) => c,
        Err(msg) => {
            console.say(&format!("[error] {msg}"));
            message_box(&msg, "Discord Kita", MB_ICONINFO);
            std::process::exit(1);
        }
    };

    console.say(&format!("config:  {}", config_path.display()));
    console.say(&format!("proxy:   {}", cfg.proxy));
    console.say(&format!("command: {} --proxy-server={}", cfg.exe_path().display(), cfg.proxy));

    if dry_run {
        console.say("[dry-run] 未启动任何进程");
        return;
    }

    let already_running = process_running(&cfg.exe_name);
    if already_running {
        console.say("[info] Discord 已在运行，只唤醒窗口");
    } else if let Err(msg) = spawn_discord(&cfg, &mut console) {
        console.say(&format!("[error] {msg}"));
        message_box(&msg, "Discord Kita", MB_ICONERROR);
        std::process::exit(1);
    }

    // A cold start needs a few seconds before the window exists.
    let timeout = if already_running {
        Duration::from_secs(5)
    } else {
        Duration::from_secs(30)
    };

    if !wake_window(&cfg.exe_name, timeout, &mut console) {
        let msg = format!(
            "未找到 {} 的窗口。\n\n如果 Discord 已经在运行，请点击系统托盘里的图标。",
            cfg.exe_name
        );
        console.say(&format!("[warn] {msg}"));
        message_box(&msg, "Discord Kita", MB_ICONINFO);
    }
}
