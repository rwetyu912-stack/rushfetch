use std::env;
use std::fs;
use std::io::{self, BufWriter, Write};
use std::path::PathBuf;
use std::process::Command;

const DEFAULT_LOGO: &str = r#"         /\
        /  \
       /    \
      /  /\  \
     /  /  \  \
    /  /    \  \
   /  /      \  \
  /  /        \  \
 /__/__________\__\"#;

const DEFAULT_CONFIG_TEMPLATE: &str = r#"# rushfetch config (~/.config/rushfetch/config)
# Semua baris diawali # adalah komentar.

# Path logo custom (kosong = pake logo Arch bawaan)
# logo = ~/.config/rushfetch/logo.txt
hide_logo = false

# Jarak antara logo dan teks
separator = "  "

# Tampilkan label (OS:, CPU:, dll)
show_keys = true

# Lebar minimum kolom label (0 = otomatis)
key_width = 4

# Warna ANSI di label
color = false

# Urutan & modul yang ditampilkan:
# pilihan: os, krn, wm, trm, cpu, gpu, ram, uptime, shell, pkgs, user
modules = os, krn, wm, trm, cpu, gpu, ram

# Custom module (boleh lebih dari satu baris custom = ...)
# format: custom = "Label|Value"
# kalau Value diawali '$', dia jalanin shell command
# placeholder: {user} {host} {distro} {krn} {uptime} {shell}
# contoh:
# custom = "Arch?|BTW I use Arch"
# custom = "Host|{user}@{host}"
# custom = "Kernel Cmd|$uname -r"
"#;

#[derive(Clone)]
struct Config {
    logo_path: Option<String>,
    hide_logo: bool,
    separator: String,
    show_keys: bool,
    key_width: usize,
    color: bool,
    modules: Vec<String>,
    customs: Vec<(String, String)>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            logo_path: None,
            hide_logo: false,
            separator: "  ".into(),
            show_keys: true,
            key_width: 0,
            color: false,
            modules: vec![
                "os".into(),
                "krn".into(),
                "wm".into(),
                "trm".into(),
                "cpu".into(),
                "gpu".into(),
                "ram".into(),
            ],
            customs: Vec::new(),
        }
    }
}

fn strip_quotes(s: &str) -> String {
    let t = s.trim();
    if (t.starts_with('"') && t.ends_with('"')) || (t.starts_with('\'') && t.ends_with('\'')) {
        if t.len() >= 2 {
            return t[1..t.len() - 1].to_string();
        }
    }
    t.to_string()
}

fn expand_tilde(path: &str) -> PathBuf {
    if let Some(rest) = path.strip_prefix("~/") {
        if let Ok(home) = env::var("HOME") {
            return PathBuf::from(home).join(rest);
        }
    }
    PathBuf::from(path)
}

fn config_path() -> PathBuf {
    if let Ok(xdg) = env::var("XDG_CONFIG_HOME") {
        if !xdg.is_empty() {
            return PathBuf::from(xdg).join("rushfetch/config");
        }
    }
    let mut p = PathBuf::from(env::var("HOME").unwrap_or_else(|_| ".".into()));
    p.push(".config/rushfetch/config");
    p
}

fn parse_config_file(path: &PathBuf, cfg: &mut Config) {
    let content = match fs::read_to_string(path) {
        Ok(c) => c,
        Err(_) => return,
    };

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (k, v) = match line.split_once('=') {
            Some((k, v)) => (k.trim(), strip_quotes(v)),
            None => continue,
        };

        match k {
            "logo" => {
                if !v.is_empty() {
                    cfg.logo_path = Some(v);
                }
            }
            "hide_logo" => cfg.hide_logo = v.eq_ignore_ascii_case("true"),
            "separator" => cfg.separator = v,
            "show_keys" => cfg.show_keys = v.eq_ignore_ascii_case("true"),
            "key_width" => {
                if let Ok(n) = v.parse::<usize>() {
                    cfg.key_width = n;
                }
            }
            "color" => cfg.color = v.eq_ignore_ascii_case("true"),
            "modules" => {
                cfg.modules = v
                    .split(',')
                    .map(|s| s.trim().to_lowercase())
                    .filter(|s| !s.is_empty())
                    .collect();
            }
            key if key == "custom" || key.starts_with("custom_") => {
                if let Some((label, val)) = v.split_once('|') {
                    cfg.customs
                        .push((label.trim().to_string(), val.trim().to_string()));
                } else {
                    cfg.customs.push(("Custom".into(), v));
                }
            }
            _ => {}
        }
    }
}

fn generate_default_config() -> Result<PathBuf, String> {
    let path = config_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("gagal buat folder config: {}", e))?;
    }
    fs::write(&path, DEFAULT_CONFIG_TEMPLATE)
        .map_err(|e| format!("gagal nulis config: {}", e))?;
    Ok(path)
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let mut cfg = Config::default();
    let mut custom_config_path: Option<PathBuf> = None;
    let mut cli_logo: Option<String> = None;
    let mut cli_modules: Option<Vec<String>> = None;
    let mut cli_sep: Option<String> = None;
    let mut cli_no_logo = false;
    let mut cli_no_keys = false;
    let mut cli_color: Option<bool> = None;
    let mut do_gen_config = false;

    let mut i = 1;
    while i < args.len() {
        let arg = &args[i];
        match arg.as_str() {
            "--gen-config" | "-g" => do_gen_config = true,
            "--no-logo" => cli_no_logo = true,
            "--no-keys" => cli_no_keys = true,
            "--color" => cli_color = Some(true),
            "--no-color" => cli_color = Some(false),
            "--logo" | "-l" => {
                if let Some(p) = args.get(i + 1) {
                    cli_logo = Some(p.clone());
                    i += 1;
                }
            }
            "--config" | "-c" => {
                if let Some(p) = args.get(i + 1) {
                    custom_config_path = Some(expand_tilde(p));
                    i += 1;
                }
            }
            "--modules" | "-m" => {
                if let Some(list) = args.get(i + 1) {
                    cli_modules = Some(
                        list.split(',')
                            .map(|s| s.trim().to_lowercase())
                            .filter(|s| !s.is_empty())
                            .collect(),
                    );
                    i += 1;
                }
            }
            "--sep" => {
                if let Some(s) = args.get(i + 1) {
                    cli_sep = Some(s.clone());
                    i += 1;
                }
            }
            _ => {
                if let Some(p) = arg.strip_prefix("--logo=") {
                    cli_logo = Some(p.to_string());
                } else if let Some(p) = arg.strip_prefix("--config=") {
                    custom_config_path = Some(expand_tilde(p));
                } else if let Some(l) = arg.strip_prefix("--modules=") {
                    cli_modules = Some(
                        l.split(',')
                            .map(|s| s.trim().to_lowercase())
                            .filter(|s| !s.is_empty())
                            .collect(),
                    );
                } else if let Some(s) = arg.strip_prefix("--sep=") {
                    cli_sep = Some(s.to_string());
                }
            }
        }
        i += 1;
    }

    if do_gen_config {
        match generate_default_config() {
            Ok(p) => println!("Config dibuat di: {}", p.display()),
            Err(e) => eprintln!("rushfetch: {}", e),
        }
        return;
    }

    // Load config: --config > ~/.config/rushfetch/config
    let cfg_file = custom_config_path.unwrap_or_else(config_path);
    parse_config_file(&cfg_file, &mut cfg);

    // Apply CLI overrides
    if let Some(l) = cli_logo {
        cfg.logo_path = Some(l);
    }
    if cli_no_logo {
        cfg.hide_logo = true;
    }
    if let Some(m) = cli_modules {
        cfg.modules = m;
    }
    if let Some(s) = cli_sep {
        cfg.separator = s;
    }
    if cli_no_keys {
        cfg.show_keys = false;
    }
    if let Some(c) = cli_color {
        cfg.color = c;
    }

    // Gather system facts
    let distro = get_distro();
    let kernel = get_kernel();
    let wm = get_wm();
    let term = get_terminal();
    let cpu = get_cpu();
    let gpu = get_gpu();
    let (used_ram, total_ram, ram_pct) = get_ram();
    let user = env::var("USER").unwrap_or_else(|_| "user".into());
    let host = fs::read_to_string("/proc/sys/kernel/hostname")
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| "host".into());
    let uptime = get_uptime();
    let shell = get_shell();
    let pkgs = get_pkg_count();

    let ctx = Placeholders {
        user: &user,
        host: &host,
        distro: &distro,
        krn: &kernel,
        uptime: &uptime,
        shell: &shell,
    };

    let mut rows: Vec<(String, String)> = Vec::new();
    for module in &cfg.modules {
        match module.as_str() {
            "os" => rows.push(("OS".into(), distro.clone())),
            "krn" => rows.push(("Krn".into(), kernel.clone())),
            "wm" => rows.push(("WM".into(), wm.clone())),
            "trm" => rows.push(("Trm".into(), term.clone())),
            "cpu" => rows.push(("CPU".into(), cpu.clone())),
            "gpu" => rows.push(("GPU".into(), gpu.clone())),
            "ram" => rows.push((
                "RAM".into(),
                format!("{:.2} GiB / {:.2} GiB ({}%)", used_ram, total_ram, ram_pct),
            )),
            "uptime" => rows.push(("Uptime".into(), uptime.clone())),
            "shell" => rows.push(("Shell".into(), shell.clone())),
            "pkgs" => rows.push(("Pkgs".into(), format!("{} (pacman)", pkgs))),
            "user" => rows.push(("User".into(), format!("{}@{}", user, host))),
            "custom" => {
                for (label, val) in &cfg.customs {
                    let resolved = resolve_custom_value(val, &ctx);
                    rows.push((label.clone(), resolved));
                }
            }
            _ => {}
        }
    }

    // Load logo
    let mut logo = if cfg.hide_logo {
        Vec::new()
    } else if let Some(ref p) = cfg.logo_path {
        match fs::read_to_string(expand_tilde(p)) {
            Ok(c) => parse_logo(&c),
            Err(_) => parse_logo(DEFAULT_LOGO),
        }
    } else {
        parse_logo(DEFAULT_LOGO)
    };

    if cfg.hide_logo {
        logo.clear();
    }

    let auto_key_width = rows.iter().map(|(k, _)| k.chars().count()).max().unwrap_or(0);
    let kw = if cfg.key_width > 0 {
        cfg.key_width.max(auto_key_width)
    } else {
        auto_key_width
    };

    let format_row = |key: &str, val: &str| -> String {
        if !cfg.show_keys {
            return val.to_string();
        }
        if cfg.color {
            format!("\x1b[36m{:<width$}\x1b[0m: {}", key, val, width = kw)
        } else {
            format!("{:<width$}: {}", key, val, width = kw)
        }
    };

    let stdout = io::stdout();
    let mut out = BufWriter::new(stdout.lock());

    if logo.is_empty() {
        for (k, v) in &rows {
            let _ = writeln!(out, "{}", format_row(k, v));
        }
    } else {
        let logo_width = logo.iter().map(|l| l.chars().count()).max().unwrap_or(0);
        let max_lines = logo.len().max(rows.len());
        for idx in 0..max_lines {
            let left = logo.get(idx).map(|s| s.as_str()).unwrap_or("");
            let right = rows
                .get(idx)
                .map(|(k, v)| format_row(k, v))
                .unwrap_or_default();
            if right.is_empty() {
                let _ = writeln!(out, "{}", left);
            } else {
                let _ = writeln!(
                    out,
                    "{:<width$}{}{}",
                    left,
                    cfg.separator,
                    right,
                    width = logo_width
                );
            }
        }
    }
    let _ = out.flush();
}

struct Placeholders<'a> {
    user: &'a str,
    host: &'a str,
    distro: &'a str,
    krn: &'a str,
    uptime: &'a str,
    shell: &'a str,
}

fn resolve_custom_value(val: &str, ctx: &Placeholders) -> String {
    let base = if let Some(cmd) = val.strip_prefix('$') {
        Command::new("sh")
            .arg("-c")
            .arg(cmd)
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default()
    } else {
        val.to_string()
    };

    base.replace("{user}", ctx.user)
        .replace("{host}", ctx.host)
        .replace("{distro}", ctx.distro)
        .replace("{krn}", ctx.krn)
        .replace("{uptime}", ctx.uptime)
        .replace("{shell}", ctx.shell)
}

fn parse_logo(content: &str) -> Vec<String> {
    let mut lines: Vec<String> = content
        .replace("\r\n", "\n")
        .lines()
        .map(|l| l.trim_end().to_string())
        .collect();

    while lines.first().map(|l| l.is_empty()).unwrap_or(false) {
        lines.remove(0);
    }
    while lines.last().map(|l| l.is_empty()).unwrap_or(false) {
        lines.pop();
    }
    if lines.is_empty() {
        return DEFAULT_LOGO.lines().map(|s| s.to_string()).collect();
    }
    lines
}

fn get_distro() -> String {
    if let Ok(content) = fs::read_to_string("/etc/os-release") {
        for line in content.lines() {
            if let Some(v) = line.strip_prefix("PRETTY_NAME=") {
                return v.trim_matches('"').to_string();
            }
        }
    }
    "Arch Linux".to_string()
}

fn get_kernel() -> String {
    fs::read_to_string("/proc/sys/kernel/osrelease")
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| "Unknown".into())
}

fn is_wm_name(name: &str) -> bool {
    matches!(
        name,
        "mango" | "sway" | "hyprland" | "river" | "wayfire" | "labwc" | "niri"
            | "kwin_wayland" | "gnome-shell" | "weston" | "Xorg" | "i3" | "bspwm"
            | "awesome" | "dwm" | "qtile" | "openbox" | "xfwm4" | "mutter"
    )
}

fn get_wm() -> String {
    let is_wayland = env::var("WAYLAND_DISPLAY").is_ok();
    if let Ok(wm) = env::var("XDG_CURRENT_DESKTOP") {
        if !wm.is_empty() {
            return if is_wayland {
                format!("{} (Wayland)", wm)
            } else {
                wm
            };
        }
    }

    let mut pid = std::process::id();
    for _ in 0..10 {
        let status = match fs::read_to_string(format!("/proc/{}/status", pid)) {
            Ok(s) => s,
            Err(_) => break,
        };
        let ppid: u32 = status
            .lines()
            .find_map(|l| l.strip_prefix("PPid:\t"))
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(0);
        if ppid <= 1 {
            break;
        }
        if let Ok(comm) = fs::read_to_string(format!("/proc/{}/comm", ppid)) {
            let name = comm.trim();
            if is_wm_name(name) {
                return if is_wayland {
                    format!("{} (Wayland)", name)
                } else {
                    name.to_string()
                };
            }
        }
        pid = ppid;
    }
    if is_wayland {
        "Unknown (Wayland)".into()
    } else {
        "Unknown".into()
    }
}

fn get_terminal() -> String {
    env::var("TERM").unwrap_or_else(|_| "foot".into())
}

fn get_shell() -> String {
    env::var("SHELL")
        .ok()
        .and_then(|s| PathBuf::from(s).file_name().map(|f| f.to_string_lossy().to_string()))
        .unwrap_or_else(|| "unknown".into())
}

fn get_uptime() -> String {
    let secs = fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|s| s.split_whitespace().next()?.parse::<f64>().ok())
        .unwrap_or(0.0) as u64;

    let d = secs / 86400;
    let h = (secs % 86400) / 3600;
    let m = (secs % 3600) / 60;

    if d > 0 {
        format!("{}d {}h {}m", d, h, m)
    } else if h > 0 {
        format!("{}h {}m", h, m)
    } else {
        format!("{}m", m)
    }
}

fn get_pkg_count() -> usize {
    fs::read_dir("/var/lib/pacman/local")
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.path().is_dir())
                .filter(|e| {
                    let n = e.file_name().to_string_lossy().to_string();
                    !n.starts_with('.') && n.contains('-')
                })
                .count()
        })
        .unwrap_or(0)
}

fn get_cpu() -> String {
    let content = match fs::read_to_string("/proc/cpuinfo") {
        Ok(c) => c,
        Err(_) => return "Unknown CPU".into(),
    };
    let raw = match content.lines().find(|l| l.starts_with("model name")) {
        Some(l) => l.split(':').nth(1).unwrap_or("").trim(),
        None => return "Unknown CPU".into(),
    };
    let model = raw
        .replace(" CPU ", " ")
        .split('@')
        .next()
        .unwrap_or(raw)
        .trim()
        .to_string();

    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(0);

    let freq = fs::read_to_string("/sys/devices/system/cpu/cpu0/cpufreq/cpuinfo_max_freq")
        .ok()
        .and_then(|s| s.trim().parse::<f64>().ok())
        .map(|khz| format!("{:.2} GHz", khz / 1_000_000.0))
        .or_else(|| {
            content
                .lines()
                .find(|l| l.starts_with("cpu MHz"))
                .and_then(|l| l.split(':').nth(1))
                .and_then(|v| v.trim().parse::<f64>().ok())
                .map(|mhz| format!("{:.2} GHz", mhz / 1000.0))
        })
        .unwrap_or_else(|| "Unknown GHz".into());

    format!("{} ({}) @ {}", model, threads, freq)
}

fn lookup_pci_name(vendor: &str, device: &str) -> Option<String> {
    let path = if std::path::Path::new("/usr/share/hwdata/pci.ids").exists() {
        "/usr/share/hwdata/pci.ids"
    } else {
        "/usr/share/misc/pci.ids"
    };
    let content = fs::read_to_string(path).ok()?;
    let vendor_prefix = format!("{}  ", vendor);
    let device_prefix = format!("\t{}  ", device);

    let mut in_vendor = false;
    for line in content.lines() {
        if !in_vendor {
            if line.starts_with(&vendor_prefix) {
                in_vendor = true;
            }
        } else {
            if line.starts_with(&device_prefix) {
                let after = line
                    .trim_start_matches('\t')
                    .get(4..)
                    .unwrap_or("")
                    .trim();
                return Some(after.to_string());
            }
            if !line.starts_with('\t') && !line.starts_with('#') && !line.is_empty() {
                break;
            }
        }
    }
    None
}

fn clean_gpu_name(mut s: String) -> String {
    if let Some(idx) = s.find("(rev ") {
        s = s[..idx].trim().to_string();
    }
    for prefix in [
        "Advanced Micro Devices, Inc. [AMD/ATI] ",
        "Advanced Micro Devices, Inc. [AMD] ",
        "Advanced Micro Devices, Inc. ",
        "[AMD/ATI] ",
        "[AMD] ",
        "NVIDIA Corporation ",
        "Intel Corporation ",
    ] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest.to_string();
            break;
        }
    }
    if s.contains("Oland XT") {
        return "AMD Radeon R5 340 [Discrete]".into();
    }
    if let (Some(open), Some(close)) = (s.find('['), s.find(']')) {
        if open < close {
            let inside = &s[open + 1..close];
            if inside.contains('/') {
                let first = inside.split('/').next().unwrap_or(inside).trim();
                let cleaned = first.replace(" OEM", "");
                let before = s[..open].trim();
                s = if before.is_empty() {
                    cleaned
                } else {
                    format!("{} {}", before, cleaned)
                };
            }
        }
    }
    if s.contains("Radeon") && !s.starts_with("AMD") {
        s = format!("AMD {}", s);
    }
    if s.chars().count() > 34 {
        s = format!("{}...", s.chars().take(31).collect::<String>());
    }
    s
}

fn get_gpu() -> String {
    if let Ok(entries) = fs::read_dir("/sys/bus/pci/devices") {
        for entry in entries.flatten() {
            let path = entry.path();
            let class = match fs::read_to_string(path.join("class")) {
                Ok(c) => c,
                Err(_) => continue,
            };
            if !class.trim().starts_with("0x03") {
                continue;
            }
            let vendor = fs::read_to_string(path.join("vendor"))
                .map(|s| s.trim().trim_start_matches("0x").to_lowercase())
                .unwrap_or_default();
            let device = fs::read_to_string(path.join("device"))
                .map(|s| s.trim().trim_start_matches("0x").to_lowercase())
                .unwrap_or_default();

            if let Some(raw_name) = lookup_pci_name(&vendor, &device) {
                return clean_gpu_name(raw_name);
            }
            return format!("GPU {}:{}", vendor, device);
        }
    }
    "Unknown GPU".into()
}

fn get_ram() -> (f64, f64, u8) {
    let content = match fs::read_to_string("/proc/meminfo") {
        Ok(c) => c,
        Err(_) => return (0.0, 0.0, 0),
    };
    let mut total_kb = 0u64;
    let mut avail_kb = 0u64;
    let mut free_kb = 0u64;
    let mut buffers_kb = 0u64;
    let mut cached_kb = 0u64;

    for line in content.lines() {
        let mut parts = line.split_whitespace();
        let key = parts.next().unwrap_or("");
        let val: u64 = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
        match key {
            "MemTotal:" => total_kb = val,
            "MemAvailable:" => avail_kb = val,
            "MemFree:" => free_kb = val,
            "Buffers:" => buffers_kb = val,
            "Cached:" => cached_kb = val,
            _ => {}
        }
    }
    if avail_kb == 0 {
        avail_kb = free_kb + buffers_kb + cached_kb;
    }
    let used_kb = total_kb.saturating_sub(avail_kb);
    let total_gib = total_kb as f64 / (1024.0 * 1024.0);
    let used_gib = used_kb as f64 / (1024.0 * 1024.0);
    let pct = if total_kb > 0 {
        ((used_kb as f64 / total_kb as f64) * 100.0).round() as u8
    } else {
        0
    };
    (used_gib, total_gib, pct)
}
