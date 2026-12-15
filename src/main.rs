use std::{
    env, fs,
    io::{self, Read, Write},
    os::unix::io::AsRawFd,
    process::Command,
    thread,
    time::{Duration, Instant},
};

const MIST: &str = "\x1b[38;2;220;223;217m";
const DIM: &str = "\x1b[38;2;139;146;141m";
const BORDER: &str = "\x1b[38;2;88;96;91m";
const SAGE: &str = "\x1b[38;2;163;184;168m";
const AMBER: &str = "\x1b[38;2;224;191;138m";
const CORAL: &str = "\x1b[38;2;224;138;138m";
const BOLD: &str = "\x1b[1m";
const RESET: &str = "\x1b[0m";
const HIDE_C: &str = "\x1b[?25l";
const SHOW_C: &str = "\x1b[?25h";
const ALT_ON: &str = "\x1b[?1049h";
const ALT_OFF: &str = "\x1b[?1049l";
const HOME: &str = "\x1b[H";
const CLEAR: &str = "\x1b[2J";
const POLLIN: i16 = 0x0001;

#[repr(C)]
struct Termios {
    c_iflag: u32,
    c_oflag: u32,
    c_cflag: u32,
    c_lflag: u32,
    c_line: u8,
    c_cc: [u8; 32],
    c_ispeed: u32,
    c_ospeed: u32,
}

#[repr(C)]
struct Winsize {
    ws_row: u16,
    ws_col: u16,
    ws_xpixel: u16,
    ws_ypixel: u16,
}

#[repr(C)]
struct PollFd {
    fd: i32,
    events: i16,
    revents: i16,
}

extern "C" {
    fn tcgetattr(fd: i32, termios_p: *mut Termios) -> i32;
    fn tcsetattr(fd: i32, optional_actions: i32, termios_p: *const Termios) -> i32;
    fn ioctl(fd: i32, request: usize, ...) -> i32;
    fn poll(fds: *mut PollFd, nfds: usize, timeout: i32) -> i32;
}

struct RawMode {
    fd: i32,
    orig: Termios,
}

impl RawMode {
    fn new() -> Option<Self> {
        let fd = io::stdin().as_raw_fd();
        unsafe {
            let mut orig: Termios = std::mem::zeroed();
            if tcgetattr(fd, &mut orig) != 0 {
                return None;
            }
            let mut raw = std::ptr::read(&orig);
            raw.c_lflag &= !(0x0002 | 0x0008);
            tcsetattr(fd, 0, &raw);
            Some(Self { fd, orig })
        }
    }
}

impl Drop for RawMode {
    fn drop(&mut self) {
        unsafe {
            tcsetattr(self.fd, 0, &self.orig);
        }
        print!("{}{}", SHOW_C, ALT_OFF);
        let _ = io::stdout().flush();
    }
}

fn term_size() -> (usize, usize) {
    unsafe {
        let mut ws: Winsize = std::mem::zeroed();
        if ioctl(io::stdout().as_raw_fd(), 0x5413, &mut ws) == 0 && ws.ws_col > 0 && ws.ws_row > 0 {
            (ws.ws_col as usize, ws.ws_row as usize)
        } else {
            (80, 24)
        }
    }
}

fn color_for(pct: f64) -> &'static str {
    if pct < 60.0 {
        SAGE
    } else if pct < 82.0 {
        AMBER
    } else {
        CORAL
    }
}

fn bar(pct: f64, width: usize) -> String {
    let p = pct.clamp(0.0, 100.0);
    let filled = ((p / 100.0) * width as f64).round() as usize;
    let empty = width.saturating_sub(filled);
    format!(
        "{}{}{}{}{}",
        color_for(p),
        "━".repeat(filled),
        BORDER,
        "─".repeat(empty),
        RESET
    )
}

fn get_os() -> String {
    if let Ok(txt) = fs::read_to_string("/etc/os-release") {
        for line in txt.lines() {
            if let Some(rest) = line.strip_prefix("PRETTY_NAME=") {
                return rest.trim_matches('"').to_string();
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

fn get_host() -> String {
    let user = env::var("USER").unwrap_or_else(|_| "user".into());
    let host = fs::read_to_string("/proc/sys/kernel/hostname")
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| "linux".into());
    format!("{}@{}", user, host)
}

fn get_wm() -> String {
    let wm = env::var("XDG_CURRENT_DESKTOP")
        .or_else(|_| env::var("DESKTOP_SESSION"))
        .unwrap_or_else(|_| {
            if Command::new("pgrep")
                .args(["-x", "mango"])
                .status()
                .map(|s| s.success())
                .unwrap_or(false)
            {
                "MangoWM".into()
            } else if env::var("WAYLAND_DISPLAY").is_ok() {
                "Wayland".into()
            } else {
                "X11".into()
            }
        });
    let proto = if env::var("WAYLAND_DISPLAY").is_ok() {
        "Wayland"
    } else {
        "X11"
    };
    let shell = env::var("SHELL")
        .ok()
        .and_then(|s| s.rsplit('/').next().map(String::from))
        .unwrap_or_else(|| "sh".into());
    format!("{} ({})  ·  {}", wm, proto, shell)
}

fn get_cpu() -> String {
    if let Ok(txt) = fs::read_to_string("/proc/cpuinfo") {
        for line in txt.lines() {
            if line.starts_with("model name") {
                if let Some((_, val)) = line.split_once(':') {
                    let mut s = val.trim().to_string();
                    for junk in ["(R)", "(TM)", "CPU", "Processor", "with Radeon Graphics"] {
                        s = s.replace(junk, "");
                    }
                    return s.split_whitespace().collect::<Vec<_>>().join(" ");
                }
            }
        }
    }
    "Unknown CPU".into()
}

fn get_gpu() -> String {
    if let Ok(out) = Command::new("lspci").output() {
        let txt = String::from_utf8_lossy(&out.stdout);
        let mut gpus = Vec::new();
        for line in txt.lines() {
            if line.contains("VGA compatible controller")
                || line.contains("3D controller")
                || line.contains("Display controller")
            {
                if let Some((_, desc)) = line.split_once(": ") {
                    let clean = if let (Some(a), Some(b)) = (desc.find('['), desc.rfind(']')) {
                        if b > a {
                            &desc[a + 1..b]
                        } else {
                            desc
                        }
                    } else {
                        desc
                    };
                    gpus.push(clean.trim().to_string());
                }
            }
        }
        if !gpus.is_empty() {
            return gpus.join(" + ");
        }
    }
    "Integrated GPU".into()
}

fn get_displays() -> String {
    if let Ok(out) = Command::new("wlr-randr").output() {
        if out.status.success() {
            let txt = String::from_utf8_lossy(&out.stdout);
            let mut mons = Vec::new();
            let mut cur = String::new();
            for line in txt.lines() {
                if !line.starts_with(' ') && !line.trim().is_empty() {
                    cur = line.split_whitespace().next().unwrap_or("").to_string();
                } else if line.contains("(current)") && !cur.is_empty() {
                    let parts: Vec<&str> = line.trim().split(',').collect();
                    if parts.len() >= 2 {
                        let res = parts[0].replace(" px", "");
                        let hz_str = parts[1]
                            .replace(" Hz (preferred, current)", "")
                            .replace(" Hz (current)", "");
                        if let Ok(hz) = hz_str.trim().parse::<f64>() {
                            mons.push(format!("{} {}@{}Hz", cur, res, hz.round() as u32));
                        }
                    }
                }
            }
            if !mons.is_empty() {
                return mons.join("  ·  ");
            }
        }
    }
    "Wayland / X11 Display".into()
}

fn read_cpu() -> (u64, u64) {
    if let Ok(txt) = fs::read_to_string("/proc/stat") {
        if let Some(first) = txt.lines().next() {
            let nums: Vec<u64> = first
                .split_whitespace()
                .skip(1)
                .filter_map(|v| v.parse::<u64>().ok())
                .collect();
            if nums.len() >= 5 {
                let idle = nums[3] + nums[4];
                let total: u64 = nums.iter().sum();
                return (idle, total);
            }
        }
    }
    (0, 0)
}

fn get_temp() -> String {
    if let Ok(entries) = fs::read_dir("/sys/class/hwmon") {
        for entry in entries.flatten() {
            let p = entry.path();
            if let Ok(name) = fs::read_to_string(p.join("name")) {
                let n = name.trim();
                if matches!(n, "k10temp" | "coretemp" | "zenpower" | "acpitz") {
                    if let Ok(raw) = fs::read_to_string(p.join("temp1_input")) {
                        if let Ok(mc) = raw.trim().parse::<f64>() {
                            return format!("  {}({:.0}°C){}", DIM, mc / 1000.0, RESET);
                        }
                    }
                }
            }
        }
    }
    String::new()
}

fn get_mem() -> (f64, f64, f64, f64, f64, f64) {
    let mut total = 0.0;
    let mut avail = 0.0;
    let mut stotal = 0.0;
    let mut sfree = 0.0;
    if let Ok(txt) = fs::read_to_string("/proc/meminfo") {
        for line in txt.lines() {
            let mut it = line.split_whitespace();
            if let (Some(k), Some(v)) = (it.next(), it.next()) {
                let val: f64 = v.parse::<f64>().unwrap_or(0.0) / 1_048_576.0;
                match k {
                    "MemTotal:" => total = val,
                    "MemAvailable:" => avail = val,
                    "SwapTotal:" => stotal = val,
                    "SwapFree:" => sfree = val,
                    _ => {}
                }
            }
        }
    }
    let used = (total - avail).max(0.0);
    let pct = if total > 0.0 { (used / total) * 100.0 } else { 0.0 };
    let sused = (stotal - sfree).max(0.0);
    let spct = if stotal > 0.0 { (sused / stotal) * 100.0 } else { 0.0 };
    (used, total, pct, sused, stotal, spct)
}

fn get_disk() -> (f64, f64, f64) {
    if let Ok(out) = Command::new("df").args(["-B1", "/"]).output() {
        let txt = String::from_utf8_lossy(&out.stdout);
        if let Some(line) = txt.lines().nth(1) {
            let cols: Vec<&str> = line.split_whitespace().collect();
            if cols.len() >= 4 {
                let tot = cols[1].parse::<f64>().unwrap_or(0.0) / 1_073_741_824.0;
                let used = cols[2].parse::<f64>().unwrap_or(0.0) / 1_073_741_824.0;
                let pct = if tot > 0.0 { (used / tot) * 100.0 } else { 0.0 };
                return (used, tot, pct);
            }
        }
    }
    (0.0, 0.0, 0.0)
}

fn read_net() -> (u64, u64) {
    let mut rx = 0u64;
    let mut tx = 0u64;
    if let Ok(txt) = fs::read_to_string("/proc/net/dev") {
        for line in txt.lines().skip(2) {
            if let Some((iface, data)) = line.split_once(':') {
                if iface.trim() == "lo" {
                    continue;
                }
                let cols: Vec<&str> = data.split_whitespace().collect();
                if cols.len() >= 9 {
                    rx += cols[0].parse::<u64>().unwrap_or(0);
                    tx += cols[8].parse::<u64>().unwrap_or(0);
                }
            }
        }
    }
    (rx, tx)
}

fn fmt_rate(bps: f64) -> String {
    if bps < 1024.0 {
        format!("{:.0} B/s", bps)
    } else if bps < 1_048_576.0 {
        format!("{:.1} KB/s", bps / 1024.0)
    } else {
        format!("{:.2} MB/s", bps / 1_048_576.0)
    }
}

fn get_uptime() -> String {
    let sec = fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|s| s.split_whitespace().next()?.parse::<f64>().ok())
        .unwrap_or(0.0) as u64;
    let m = (sec / 60) % 60;
    let h = (sec / 3600) % 24;
    let d = sec / 86400;
    if d > 0 {
        format!("{}d {}h {}m", d, h, m)
    } else {
        format!("{}h {}m", h, m)
    }
}

fn visible_len(s: &str) -> usize {
    let mut len = 0;
    let mut in_esc = false;
    for ch in s.chars() {
        if in_esc {
            if ch == 'm' {
                in_esc = false;
            }
        } else if ch == '\x1b' {
            in_esc = true;
        } else {
            len += if ch == '🌲' { 2 } else { 1 };
        }
    }
    len
}

fn pad_vis(s: &str, width: usize) -> String {
    let vlen = visible_len(s);
    format!("{}{}", s, " ".repeat(width.saturating_sub(vlen)))
}

fn trunc(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

fn main() {
    let os_name = get_os();
    let kernel = get_kernel();
    let host = get_host();
    let wm = get_wm();
    let cpu_name = get_cpu();
    let gpu_name = get_gpu();
    let displays = get_displays();

    let (mut prev_idle, mut prev_tot) = read_cpu();
    let (mut prev_rx, mut prev_tx) = read_net();
    let mut prev_t = Instant::now();

    let _raw = RawMode::new();
    print!("{}{}{}", ALT_ON, HIDE_C, CLEAR);
    let _ = io::stdout().flush();

    let stdin_fd = io::stdin().as_raw_fd();
    let w = 68usize;

    loop {
        thread::sleep(Duration::from_millis(800));
        let now = Instant::now();
        let dt = now.duration_since(prev_t).as_secs_f64().max(0.1);
        prev_t = now;

        let (idle, tot) = read_cpu();
        let d_tot = tot.saturating_sub(prev_tot);
        let d_idle = idle.saturating_sub(prev_idle);
        let cpu_pct = if d_tot > 0 {
            (1.0 - (d_idle as f64 / d_tot as f64)) * 100.0
        } else {
            0.0
        };
        prev_idle = idle;
        prev_tot = tot;

        let (rx, tx) = read_net();
        let rx_rate = fmt_rate(rx.saturating_sub(prev_rx) as f64 / dt);
        let tx_rate = fmt_rate(tx.saturating_sub(prev_tx) as f64 / dt);
        prev_rx = rx;
        prev_tx = tx;

        let (m_used, m_tot, m_pct, s_used, s_tot, s_pct) = get_mem();
        let (d_used, d_tot_gb, d_pct) = get_disk();
        let temp = get_temp();

        let rows = [
            format!(
                "{}{}  🌲  FactFetch  ·  {}{}  {}·  up {}{}",
                SAGE,
                BOLD,
                host,
                RESET,
                DIM,
                get_uptime(),
                RESET
            ),
            String::new(),
            format!("  {}OS{}       {}{}{}", DIM, RESET, MIST, trunc(&os_name, 54), RESET),
            format!("  {}Kernel{}   {}{}{}", DIM, RESET, MIST, trunc(&kernel, 54), RESET),
            format!("  {}WM{}       {}{}{}", DIM, RESET, MIST, trunc(&wm, 54), RESET),
            format!("  {}CPU{}      {}{}{}", DIM, RESET, MIST, trunc(&cpu_name, 54), RESET),
            format!("  {}GPU{}      {}{}{}", DIM, RESET, MIST, trunc(&gpu_name, 54), RESET),
            format!("  {}Display{}  {}{}{}", DIM, RESET, MIST, trunc(&displays, 54), RESET),
            String::new(),
            format!(
                "  {}CPU{}      {}  {}{}{:5.1}%{}{}",
                DIM,
                RESET,
                bar(cpu_pct, 26),
                color_for(cpu_pct),
                BOLD,
                cpu_pct,
                RESET,
                temp
            ),
            format!(
                "  {}RAM{}      {}  {}{}{:4.1}{}/{:.1} GB ({:.0}%){}",
                DIM,
                RESET,
                bar(m_pct, 26),
                color_for(m_pct),
                BOLD,
                m_used,
                DIM,
                m_tot,
                m_pct,
                RESET
            ),
            format!(
                "  {}Swap{}     {}  {}{}{:4.1}{}/{:.1} GB ({:.0}%){}",
                DIM,
                RESET,
                bar(s_pct, 26),
                color_for(s_pct),
                BOLD,
                s_used,
                DIM,
                s_tot,
                s_pct,
                RESET
            ),
            format!(
                "  {}Disk /{}   {}  {}{}{:4.0}{}/{:.0} GB ({:.0}%){}",
                DIM,
                RESET,
                bar(d_pct, 26),
                color_for(d_pct),
                BOLD,
                d_used,
                DIM,
                d_tot_gb,
                d_pct,
                RESET
            ),
            String::new(),
            format!(
                "  {}Net{}      {}↓ {:<12}{}  {}↑ {:<12}{}     {}[q to quit]{}",
                DIM, RESET, SAGE, rx_rate, RESET, MIST, tx_rate, RESET, DIM, RESET
            ),
        ];

        let (cols, lines_h) = term_size();
        let top_pad = lines_h.saturating_sub(rows.len() + 2) / 2;
        let left_pad = " ".repeat(cols.saturating_sub(w + 2) / 2);

        let mut frame = String::with_capacity(4096);
        frame.push_str(HOME);
        frame.push_str(&"\n".repeat(top_pad));
        frame.push_str(&format!("{}{}╭{}╮{}\n", left_pad, BORDER, "─".repeat(w), RESET));
        for r in &rows {
            frame.push_str(&format!(
                "{}{}│{}{}{}│{}\n",
                left_pad,
                BORDER,
                RESET,
                pad_vis(r, w),
                BORDER,
                RESET
            ));
        }
        frame.push_str(&format!("{}{}╰{}╯{}", left_pad, BORDER, "─".repeat(w), RESET));

        print!("{}", frame);
        let _ = io::stdout().flush();

        let mut pfd = PollFd {
            fd: stdin_fd,
            events: POLLIN,
            revents: 0,
        };
        if unsafe { poll(&mut pfd, 1, 0) } > 0 {
            let mut buf = [0u8; 1];
            if io::stdin().read(&mut buf).unwrap_or(0) == 1
                && matches!(buf[0], b'q' | b'Q' | 0x1b | 0x03)
            {
                break;
            }
        }
    }
}

// FactFetch v1.0.0
