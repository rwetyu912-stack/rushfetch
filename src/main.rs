use std::env;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Write};
use std::path::PathBuf;

const VERSION: &str = "3.0.0";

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
    -l, --logo <PATH>    Use ASCII art from file
        --no-logo        Hide logo (text only)
    -h, --help           Show this help
    -v, --version        Show version

AUTO:
    ~/.config/rushfetch/logo.txt
";

// ---------- CLI ----------

struct Cli {
    logo: Option<String>,
    no_logo: bool,
}

fn parse_args() -> Cli {
    let mut cli = Cli { logo: None, no_logo: false };
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => { print!("{}", HELP); std::process::exit(0); }
            "-v" | "--version" => { println!("rushfetch {}", VERSION); std::process::exit(0); }
            "--no-logo" => cli.no_logo = true,
            "-l" | "--logo" => cli.logo = args.next(),
            s if s.starts_with("--logo=") => cli.logo = Some(s[7..].to_string()),
            _ => {}
        }
    }
    cli
}

// ---------- Logo ----------

fn load_logo(cli: &Cli) -> Vec<String> {
    if cli.no_logo {
        return Vec::new();
    }
    if let Some(ref path) = cli.logo {
        if let Ok(c) = fs::read_to_string(path) {
            return parse_logo(&c);
        }
    }
    if let Ok(home) = env::var("HOME") {
        let p = PathBuf::from(home).join(".config/rushfetch/logo.txt");
        if let Ok(c) = fs::read_to_string(&p) {
            return parse_logo(&c);
        }
    }
    parse_logo(DEFAULT_LOGO)
}

fn parse_logo(content: &str) -> Vec<String> {
    let normalized = content.replace("\r\n", "\n");
    let mut lines: Vec<String> = normalized.lines().map(|l| l.trim_end().to_string()).collect();
    while lines.first().map_or(false, |l| l.is_empty()) {
        lines.remove(0);
    }
    while lines.last().map_or(false, |l| l.is_empty()) {
        lines.pop();
    }
    if lines.is_empty() {
        return DEFAULT_LOGO.lines().map(String::from).collect();
    }
    lines
}

// ---------- System detection ----------

fn get_distro() -> String {
    if let Ok(f) = File::open("/etc/os-release") {
        for line in BufReader::new(f).lines().flatten() {
            if let Some(v) = line.strip_prefix("PRETTY_NAME=") {
                return v.trim_matches('"').to_string();
            }
        }
    }
    "Linux".into()
}

fn get_kernel() -> String {
    fs::read_to_string("/proc/sys/kernel/osrelease")
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| "Unknown".into())
}

fn is_wm_name(name: &str) -> bool {
    matches!(name,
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
    let ppid: u32 = rest.split_whitespace().nth(1)?.parse().ok()?;
    Some((ppid, comm))
}

fn fmt_wm(name: &str, wayland: bool) -> String {
    let n = name.split(':').next().unwrap_or(name).trim();
    if wayland { format!("{} (Wayland)", n) } else { n.into() }
}

fn get_wm() -> String {
    let wayland = env::var_os("WAYLAND_DISPLAY").is_some();
    for key in ["XDG_CURRENT_DESKTOP", "XDG_SESSION_DESKTOP", "DESKTOP_SESSION"] {
        if let Ok(v) = env::var(key) {
            let v = v.trim();
            if !v.is_empty() {
                return fmt_wm(v, wayland);
            }
        }
    }
    if env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
        return fmt_wm("hyprland", wayland);
    }
    if env::var_os("SWAYSOCK").is_some() {
        return fmt_wm("sway", wayland);
    }
    if env::var_os("I3SOCK").is_some() {
        return fmt_wm("i3", wayland);
    }

    let mut pid = std::process::id();
    for _ in 0..12 {
        let (ppid, _) = match read_ppid(pid) { Some(x) => x, None => break };
        if ppid <= 1 { break; }
        if let Some((_, comm)) = read_ppid(ppid) {
            if is_wm_name(&comm) {
                return fmt_wm(&comm, wayland);
            }
        }
        pid = ppid;
    }
    if wayland { "Unknown (Wayland)".into() } else { "Unknown".into() }
}

fn get_terminal() -> String {
    env::var("TERM_PROGRAM").ok().filter(|s| !s.is_empty())
        .or_else(|| env::var("TERM").ok())
        .unwrap_or_else(|| "foot".into())
}

fn parse_cpu_range(s: &str) -> usize {
    let mut count = 0usize;
    for part in s.trim().split(',') {
        if let Some((a, b)) = part.split_once('-') {
            if let (Ok(a), Ok(b)) = (a.trim().parse::<usize>(), b.trim().parse::<usize>()) {
                count += b.saturating_sub(a) + 1;
            }
        } else if part.trim().parse::<usize>().is_ok() {
            count += 1;
        }
    }
    count
}

fn get_threads() -> usize {
    for path in ["/sys/devices/system/cpu/online", "/sys/devices/system/cpu/possible"] {
        if let Ok(s) = fs::read_to_string(path) {
            let n = parse_cpu_range(&s);
            if n > 0 { return n; }
        }
    }
    std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1)
}

fn parse_ghz(s: &str) -> Option<f64> {
    let l = s.trim().to_lowercase();
    if let Some(x) = l.strip_suffix("ghz") {
        x.trim().parse().ok()
    } else if let Some(x) = l.strip_suffix("mhz") {
        x.trim().parse::<f64>().ok().map(|v| v / 1000.0)
    } else {
        None
    }
}

fn get_cpu() -> String {
    let file = match File::open("/proc/cpuinfo") {
        Ok(f) => f,
        Err(_) => return "Unknown CPU".into(),
    };
    let mut model_raw = String::new();
    let mut model_freq: Option<f64> = None;
    for line in BufReader::new(file).lines().flatten() {
        if let Some(rest) = line.strip_prefix("model name") {
            if let Some((_, raw)) = rest.split_once(':') {
                let raw = raw.trim();
                let (m, f) = match raw.split_once('@') {
                    Some((a, b)) => (a.trim().to_string(), parse_ghz(b)),
                    None => (raw.to_string(), None),
                };
                model_raw = m;
                model_freq = f;
                break;
            }
        }
    }
    if model_raw.is_empty() {
        return "Unknown CPU".into();
    }
    let model = model_raw.replace(" CPU ", " ").trim().to_string();
    let threads = get_threads();

    let freq = fs::read_to_string("/sys/devices/system/cpu/cpu0/cpufreq/cpuinfo_max_freq")
        .ok()
        .and_then(|s| s.trim().parse::<f64>().ok())
        .map(|khz| khz / 1_000_000.0)
        .or(model_freq);

    match freq {
        Some(g) if g > 0.0 => format!("{} ({}) @ {:.2} GHz", model, threads, g),
        _ => format!("{} ({})", model, threads),
    }
}

const GPU_PREFIXES: &[&str] = &[
    "Advanced Micro Devices, Inc. [AMD/ATI] ",
    "Advanced Micro Devices, Inc. [AMD] ",
    "Advanced Micro Devices, Inc. ",
    "[AMD/ATI] ", "[AMD] ",
    "NVIDIA Corporation ",
    "Intel Corporation ",
];

fn lookup_pci_name(vendor: &str, device: &str) -> Option<String> {
    let path = if fs::metadata("/usr/share/hwdata/pci.ids").is_ok() {
        "/usr/share/hwdata/pci.ids"
    } else {
        "/usr/share/misc/pci.ids"
    };
    let file = File::open(path).ok()?;
    let vendor_prefix = format!("{}  ", vendor);
    let device_prefix = format!("\t{}  ", device);
    let mut in_vendor = false;

    for line in BufReader::new(file).lines().flatten() {
        if !in_vendor {
            if line.starts_with(&vendor_prefix) {
                in_vendor = true;
            }
        } else if line.starts_with(&device_prefix) {
            return Some(
                line.trim_start_matches('\t')
                    .get(4..)
                    .unwrap_or("")
                    .trim()
                    .to_string(),
            );
        } else if !line.starts_with('\t') && !line.starts_with('#') && !line.is_empty() {
            break;
        }
    }
    None
}

fn strip_gpu_prefix(s: &str) -> String {
    for p in GPU_PREFIXES {
        if let Some(rest) = s.strip_prefix(p) {
            return rest.to_string();
        }
    }
    s.to_string()
}

fn clean_gpu_name(mut s: String) -> String {
    if let Some(idx) = s.find("(rev ") {
        s.truncate(idx);
    }
    let trimmed = s.trim().to_string();
    s = strip_gpu_prefix(&trimmed);

    if s.contains("Oland XT") {
        return "AMD Radeon R5 340 [Discrete]".into();
    }
    if let (Some(o), Some(c)) = (s.find('['), s.find(']')) {
        if o < c {
            let inside = &s[o + 1..c];
            if inside.contains('/') {
                let first = inside
                    .split('/')
                    .next()
                    .unwrap_or(inside)
                    .trim()
                    .replace(" OEM", "");
                let before = s[..o].trim().to_string();
                s = if before.is_empty() {
                    first
                } else {
                    format!("{} {}", before, first)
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
            let class = fs::read_to_string(path.join("class"))
                .ok()
                .and_then(|s| u32::from_str_radix(s.trim().trim_start_matches("0x"), 16).ok())
                .unwrap_or(0);
            if (class >> 16) != 0x03 {
                continue;
            }
            let priority = match (class >> 8) & 0xFF {
                0x00 => 0u8, // VGA
                0x02 => 1,   // 3D
                0x80 => 2,   // Display
                _ => 3,
            };
            let vendor = fs::read_to_string(path.join("vendor"))
                .ok()
                .map(|s| s.trim().trim_start_matches("0x").to_lowercase())
                .unwrap_or_default();
            let device = fs::read_to_string(path.join("device"))
                .ok()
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
    let file = match File::open("/proc/meminfo") {
        Ok(f) => f,
        Err(_) => return (0.0, 0.0, 0),
    };
    let mut total_kb = 0u64;
    let mut avail_kb = 0u64;
    let mut have_total = false;
    let mut have_avail = false;

    for line in BufReader::new(file).lines().flatten() {
        if !have_total {
            if let Some(v) = line.strip_prefix("MemTotal:") {
                total_kb = v.split_whitespace().next().and_then(|x| x.parse().ok()).unwrap_or(0);
                have_total = true;
            }
        }
        if !have_avail {
            if let Some(v) = line.strip_prefix("MemAvailable:") {
                avail_kb = v.split_whitespace().next().and_then(|x| x.parse().ok()).unwrap_or(0);
                have_avail = true;
            }
        }
        if have_total && have_avail {
            break;
        }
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

// ---------- Output ----------

fn render(logo: &[String], info: &[String]) -> String {
    let mut out = String::with_capacity(512);
    if logo.is_empty() {
        for line in info {
            out.push_str(line);
            out.push('\n');
        }
        return out;
    }
    let logo_width = logo.iter().map(|l| l.chars().count()).max().unwrap_or(0);
    let max_lines = logo.len().max(info.len());
    for i in 0..max_lines {
        let left = logo.get(i).map_or("", |s| s.as_str());
        let right = info.get(i).map_or("", |s| s.as_str());
        if right.is_empty() {
            out.push_str(left);
        } else {
            out.push_str(left);
            for _ in 0..logo_width.saturating_sub(left.chars().count()) {
                out.push(' ');
            }
            out.push_str("  ");
            out.push_str(right);
        }
        out.push('\n');
    }
    out
}

fn main() {
    let cli = parse_args();
    let (u, t, p) = get_ram();
    let info = [
        format!("OS:  {}", get_distro()),
        format!("Krn: {}", get_kernel()),
        format!("WM:  {}", get_wm()),
        format!("Trm: {}", get_terminal()),
        format!("CPU: {}", get_cpu()),
        format!("GPU: {}", get_gpu()),
        format!("RAM: {:.2} GiB / {:.2} GiB ({}%)", u, t, p),
    ];
    let logo = load_logo(&cli);
    let out = render(&logo, &info);
    let _ = io::stdout().lock().write_all(out.as_bytes());
}
