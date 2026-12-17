use std::env;
use std::fs;
use std::io::{self, BufWriter, Write};
use std::path::PathBuf;

// Logo default Arch simetris, rata kiri (max width = 19)
const DEFAULT_LOGO: &str = r#"         /\
        /  \
       /    \
      /  /\  \
     /  /  \  \
    /  /    \  \
   /  /      \  \
  /  /        \  \
 /__/__________\__\"#;

fn load_logo() -> Vec<String> {
    let args: Vec<String> = env::args().collect();
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--logo" || args[i] == "-l" {
            if let Some(path) = args.get(i + 1) {
                if let Ok(c) = fs::read_to_string(path) {
                    return parse_logo(&c);
                }
            }
            i += 2;
            continue;
        }
        if let Some(path) = args[i].strip_prefix("--logo=") {
            if let Ok(c) = fs::read_to_string(path) {
                return parse_logo(&c);
            }
        }
        i += 1;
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

    // 1. Cek XDG_CURRENT_DESKTOP instan
    if let Ok(wm) = env::var("XDG_CURRENT_DESKTOP") {
        if !wm.is_empty() {
            return if is_wayland {
                format!("{} (Wayland)", wm)
            } else {
                wm
            };
        }
    }

    // 2. Walk PPID dari proses ini tanpa fork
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

    // Ambil max freq dari cpufreq (kHz -> GHz), fallback ke cpu MHz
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
            // 0x030000 = VGA, 0x030200 = 3D, 0x038000 = Display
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

fn main() {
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

    let logo = load_logo();
    let logo_width = logo.iter().map(|l| l.chars().count()).max().unwrap_or(0);
    let max_lines = logo.len().max(info.len());

    let stdout = io::stdout();
    let mut out = BufWriter::new(stdout.lock());
    for i in 0..max_lines {
        let left = logo.get(i).map(|s| s.as_str()).unwrap_or("");
        let right = info.get(i).map(|s| s.as_str()).unwrap_or("");
        if right.is_empty() {
            let _ = writeln!(out, "{}", left);
        } else {
            let _ = writeln!(out, "{:<width$}  {}", left, right, width = logo_width);
        }
    }
    let _ = out.flush();
}
