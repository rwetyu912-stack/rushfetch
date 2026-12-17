use std::env;
use std::fs;
use std::io::{self, BufRead, BufReader, Write};
use std::path::PathBuf;

const VERSION: &str = "0.2.2";

const DEFAULT_LOGO: &str = r#"         /\
        /  \
       /    \
      /  /\  \
     /  /  \  \
    /  /    \  \
   /  /      \  \
  /  /        \  \
 /__/__________\__\"#;

const HELP: &str = "\
rushfetch - fast system info fetch tool

USAGE:
    rushfetch [OPTIONS]

OPTIONS:
    -l, --logo <PATH>    Pakai logo ASCII dari file
        --no-logo        Sembunyiin logo (info doang)
    -h, --help           Tampilin bantuan
    -v, --version        Tampilin versi

LOGO OTOMATIS:
    ~/.config/rushfetch/logo.txt
";

#[derive(Clone, Copy)]
struct Options {
    logo_path: Option<&'static str>, // unused placeholder, real path stored as String
}

fn parse_args() -> (Option<String>, bool, bool) {
    // returns (logo_path, no_logo, exited)
    let args: Vec<String> = env::args().skip(1).collect();
    let mut logo: Option<String> = None;
    let mut no_logo = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--help" | "-h" => {
                print!("{}", HELP);
                std::process::exit(0);
            }
            "--version" | "-v" => {
                println!("rushfetch {}", VERSION);
                std::process::exit(0);
            }
            "--no-logo" => no_logo = true,
            "--logo" | "-l" => {
                if let Some(p) = args.get(i + 1) {
                    logo = Some(p.clone());
                    i += 1;
                }
            }
            s if s.starts_with("--logo=") => {
                logo = Some(s[7..].to_string());
            }
            _ => {}
        }
        i += 1;
    }
    (logo, no_logo, false)
}

fn load_logo(cli: Option<String>, no_logo: bool) -> Vec<String> {
    if no_logo {
        return Vec::new();
    }
    if let Some(path) = cli {
        if let Ok(c) = fs::read_to_string(&path) {
            return parse_logo(&c);
        }
    }
    if let Ok(home) = env::var("HOME") {
        let mut p = PathBuf::from(home);
        p.push(".config/rushfetch/logo.txt");
        if let Ok(c) = fs::read_to_string(&p) {
            return parse_logo(&c);
        }
    }
    parse_logo(DEFAULT_LOGO)
}

fn parse_logo(content: &str) -> Vec<String> {
    let normalized = content.replace("\r\n", "\n");
    let mut lines: Vec<String> = normalized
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
        let mut name: Option<String> = None;
        for line in content.lines() {
            if let Some(v) = line.strip_prefix("PRETTY_NAME=") {
                return v.trim_matches('"').to_string();
            }
            if name.is_none() {
                if let Some(v) = line.strip_prefix("NAME=") {
                    name = Some(v.trim_matches('"').to_string());
                }
            }
        }
        if let Some(n) = name {
            return n;
        }
    }
    "Linux".to_string()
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

fn read_ppid(pid: u32) -> Option<(u32, String)> {
    let s = fs::read_to_string(format!("/proc/{}/stat", pid)).ok()?;
    let open = s.find('(')?;
    let close = s.rfind(')')?;
    let comm = s.get(open + 1..close)?.to_string();
    let rest = s.get(close + 2..)?;
    let mut it = rest.split_whitespace();
    let _state = it.next()?;
    let ppid: u32 = it.next()?.parse().ok()?;
    Some((ppid, comm))
}

fn fmt_wm(name: &str, wayland: bool) -> String {
    let n = name.split(':').next().unwrap_or(name).trim();
    if wayland {
        format!("{} (Wayland)", n)
    } else {
        n.to_string()
    }
}

fn get_wm() -> String {
    let is_wayland = env::var_os("WAYLAND_DISPLAY").is_some();

    // Fast path: env vars
    for key in ["XDG_CURRENT_DESKTOP", "XDG_SESSION_DESKTOP", "DESKTOP_SESSION"] {
        if let Ok(v) = env::var(key) {
            let v = v.trim();
            if !v.is_empty() {
                return fmt_wm(v, is_wayland);
            }
        }
    }
    if env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
        return fmt_wm("hyprland", is_wayland);
    }
    if env::var_os("SWAYSOCK").is_some() {
        return fmt_wm("sway", is_wayland);
    }
    if env::var_os("I3SOCK").is_some() {
        return fmt_wm("i3", is_wayland);
    }

    // Fallback: walk PPID
    let mut pid = std::process::id();
    for _ in 0..12 {
        let (ppid, _) = match read_ppid(pid) {
            Some(x) => x,
            None => break,
        };
        if ppid <= 1 {
            break;
        }
        if let Some((_, comm)) = read_ppid(ppid) {
            if is_wm_name(&comm) {
                return fmt_wm(&comm, is_wayland);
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
    env::var("TERM_PROGRAM")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| env::var("TERM").ok())
        .unwrap_or_else(|| "foot".into())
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

    // Pisahin model vs freq bawaan di nama
    let (model_raw, model_freq) = match raw.split_once('@') {
        Some((m, f)) => {
            let fl = f.trim().to_lowercase();
            let ghz = if let Some(x) = fl.strip_suffix("ghz") {
                x.trim().parse::<f64>().ok()
            } else if let Some(x) = fl.strip_suffix("mhz") {
                x.trim().parse::<f64>().ok().map(|v| v / 1000.0)
            } else {
                None
            };
            (m.trim(), ghz)
        }
        None => (raw.trim(), None),
    };

    let model = model_raw
        .replace(" CPU ", " ")
        .replace("  ", " ")
        .trim()
        .to_string();

    // Jumlah thread dari cpuinfo (hemat syscall)
    let threads = content
        .lines()
        .filter(|l| l.starts_with("processor"))
        .count();

    // Freq prioritas: cpuinfo_max_freq > model_freq > rata-rata cpu MHz
    let max_freq_ghz = fs::read_to_string("/sys/devices/system/cpu/cpu0/cpufreq/cpuinfo_max_freq")
        .ok()
        .and_then(|s| s.trim().parse::<f64>().ok())
        .map(|khz| khz / 1_000_000.0);

    let freq = if let Some(g) = max_freq_ghz {
        g
    } else if let Some(g) = model_freq {
        g
    } else {
        let mut sum = 0.0;
        let mut cnt = 0u32;
        for l in content.lines() {
            if l.starts_with("cpu MHz") {
                if let Some(v) = l.split(':').nth(1).and_then(|v| v.trim().parse::<f64>().ok()) {
                    sum += v;
                    cnt += 1;
                }
            }
        }
        if cnt > 0 {
            (sum / cnt as f64) / 1000.0
        } else {
            0.0
        }
    };

    if freq > 0.0 {
        format!("{} ({}) @ {:.2} GHz", model, threads, freq)
    } else {
        format!("{} ({})", model, threads)
    }
}

fn lookup_pci_name(vendor: &str, device: &str) -> Option<String> {
    let path = if std::path::Path::new("/usr/share/hwdata/pci.ids").exists() {
        "/usr/share/hwdata/pci.ids"
    } else {
        "/usr/share/misc/pci.ids"
    };
    let file = fs::File::open(path).ok()?;
    let reader = BufReader::new(file);

    let vendor_prefix = format!("{}  ", vendor);
    let device_prefix = format!("\t{}  ", device);

    let mut in_vendor = false;
    for line in reader.lines().flatten() {
        if !in_vendor {
            if line.starts_with(&vendor_prefix) {
                in_vendor = true;
            }
        } else if line.starts_with(&device_prefix) {
            let after = line.trim_start_matches('\t').get(4..).unwrap_or("").trim();
            return Some(after.to_string());
        } else if !line.starts_with('\t') && !line.starts_with('#') && !line.is_empty() {
            break;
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
    let mut devices: Vec<(u8, String)> = Vec::new();

    if let Ok(entries) = fs::read_dir("/sys/bus/pci/devices") {
        for entry in entries.flatten() {
            let path = entry.path();
            let class_raw = match fs::read_to_string(path.join("class")) {
                Ok(c) => c,
                Err(_) => continue,
            };
            let class_str = class_raw.trim().trim_start_matches("0x");
            let class = match u32::from_str_radix(class_str, 16) {
                Ok(v) => v,
                Err(_) => continue,
            };
            // Class 0x03 = display controller
            if (class >> 16) != 0x03 {
                continue;
            }
            let subclass = (class >> 8) & 0xFF;
            let priority = match subclass {
                0x00 => 0u8, // VGA
                0x02 => 1u8, // 3D
                0x80 => 2u8, // Display
                _ => 3u8,
            };

            let vendor = fs::read_to_string(path.join("vendor"))
                .map(|s| s.trim().trim_start_matches("0x").to_lowercase())
                .unwrap_or_default();
            let device = fs::read_to_string(path.join("device"))
                .map(|s| s.trim().trim_start_matches("0x").to_lowercase())
                .unwrap_or_default();

            if vendor.is_empty() || device.is_empty() {
                continue;
            }

            let name = lookup_pci_name(&vendor, &device)
                .map(clean_gpu_name)
                .unwrap_or_else(|| format!("GPU {}:{}", vendor, device));

            devices.push((priority, name));
        }
    }

    devices.sort_by_key(|(p, _)| *p);
    devices
        .into_iter()
        .next()
        .map(|(_, n)| n)
        .unwrap_or_else(|| "Unknown GPU".into())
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

fn main() {
    let (cli_logo, no_logo, _) = parse_args();

    let distro = get_distro();
    let kernel = get_kernel();
    let wm = get_wm();
    let term = get_terminal();
    let cpu = get_cpu();
    let gpu = get_gpu();
    let (used_ram, total_ram, ram_pct) = get_ram();

    let info = [
        format!("OS:  {}", distro),
        format!("Krn: {}", kernel),
        format!("WM:  {}", wm),
        format!("Trm: {}", term),
        format!("CPU: {}", cpu),
        format!("GPU: {}", gpu),
        format!(
            "RAM: {:.2} GiB / {:.2} GiB ({}%)",
            used_ram, total_ram, ram_pct
        ),
    ];

    let logo = load_logo(cli_logo, no_logo);

    let mut out = String::with_capacity(1024);

    if logo.is_empty() {
        for line in &info {
            out.push_str(line);
            out.push('\n');
        }
    } else {
        let logo_width = logo.iter().map(|l| l.chars().count()).max().unwrap_or(0);
        let max_lines = logo.len().max(info.len());
        for i in 0..max_lines {
            let left = logo.get(i).map(|s| s.as_str()).unwrap_or("");
            let right = info.get(i).map(|s| s.as_str()).unwrap_or("");
            if right.is_empty() {
                out.push_str(left);
                out.push('\n');
            } else {
                out.push_str(left);
                let pad = logo_width.saturating_sub(left.chars().count());
                for _ in 0..pad {
                    out.push(' ');
                }
                out.push_str("  ");
                out.push_str(right);
                out.push('\n');
            }
        }
    }

    let _ = io::stdout().lock().write_all(out.as_bytes());
}
