//! Screen capture and ordinary mouse/keyboard input. Never opens the Roblox process.
use crate::{auto::Auto, learn::{Press, Recording, Shot, BAND}, engine::{Io, Key}, hotbar::{self, Word}, ocr::Reader, profile::{Region, StrikeKey}, vision::Frame};
use std::{sync::{atomic::{AtomicBool, Ordering}, Mutex}, mem::{size_of, zeroed}, ptr::{null, null_mut}, time::{Duration, Instant}};
use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::Gdi::*,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn roblox() -> Option<HWND> {
    let title = wide("Roblox");
    unsafe {
        let mut h = FindWindowW(wide("WINDOWSCLIENT").as_ptr(), title.as_ptr());
        if h.is_null() {
            h = FindWindowW(null(), title.as_ptr());
        }
        (!h.is_null()).then_some(h)
    }
}

pub fn roblox_found() -> bool {
    roblox().is_some()
}

/// Client area on screen: x, y, width, height.
fn client(h: HWND) -> Option<(i32, i32, i32, i32)> {
    unsafe {
        let (mut r, mut p): (RECT, POINT) = (zeroed(), zeroed());
        if GetClientRect(h, &mut r) == 0 || ClientToScreen(h, &mut p) == 0 || r.right < 100 || r.bottom < 100 {
            return None;
        }
        Some((p.x, p.y, r.right, r.bottom))
    }
}

/// The game's area on screen: x, y, width, height in real pixels.
pub fn window() -> Option<(i32, i32, i32, i32)> {
    client(roblox()?)
}

/// One of our own windows no longer takes the keyboard from Roblox when it's clicked.
pub fn stay_behind(title: &str, on: bool) {
    unsafe {
        let h = FindWindowW(null(), wide(title).as_ptr());
        let mut owner = 0;
        if h.is_null() || GetWindowThreadProcessId(h, &mut owner) == 0 || owner != std::process::id() {
            return;
        }
        let (style, bit) = (GetWindowLongPtrW(h, GWL_EXSTYLE), WS_EX_NOACTIVATE as isize);
        let want = if on { style | bit } else { style & !bit };
        if want != style {
            SetWindowLongPtrW(h, GWL_EXSTYLE, want);
        }
    }
}

/// Windows closes this program when Starlight ends, even if it crashes.
pub fn end_with_us(child: &std::process::Child) {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::JobObjects::*;
    unsafe {
        // Never closed on purpose: it closes when this process does.
        let job = CreateJobObjectW(null(), null());
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = zeroed();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(job, JobObjectExtendedLimitInformation, (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(), size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32);
        AssignProcessToJobObject(job, child.as_raw_handle().cast());
    }
}

/// Keys a rod could need. Walking, the shake keys and the hotbar don't count.
fn watched_keys() -> Vec<(u16, String)> {
    let mut keys = vec![(VK_LBUTTON, "CLICK".to_string()), (VK_SHIFT, "SHIFT".into()), (VK_CONTROL, "CTRL".into()), (VK_MENU, "ALT".into()), (VK_SPACE, "SPACE".into())];
    keys.extend(('A'..='Z').filter(|c| !"WASD".contains(*c)).map(|c| (c as u16, c.to_string())));
    keys
}

/// Watches someone fish by hand. Sends no input, and only looks at keys while Roblox is in front.
/// `names` are the rods that already have a macro.
pub fn record(auto: &Auto, names: &[String], stop: &AtomicBool, longest: f32) -> Recording {
    let (start, mut r) = (Instant::now(), Recording::default());
    let now = || start.elapsed().as_secs_f32();
    let over = AtomicBool::new(false);
    let front = || roblox().is_some_and(|h| h == unsafe { GetForegroundWindow() });
    // Every change of the mouse button, every press, and every look at the hotbar.
    let (mouse, presses) = (Mutex::new(vec![(0.0f32, false)]), Mutex::new(vec![]));
    let (bar, read) = (Mutex::new(vec![]), Mutex::new(vec![]));
    let whole = [0.0, 0.0, 1.0, 1.0];
    std::thread::scope(|scope| {
        // Keys have their own thread, so a quick tap is never missed.
        scope.spawn(|| {
            let keys = watched_keys();
            let mut was = vec![true; keys.len()];
            while !over.load(Ordering::Relaxed) {
                let here = front();
                for ((vk, name), was) in keys.iter().zip(&mut was) {
                    let down = here && key_down(*vk);
                    if down != *was && *vk == VK_LBUTTON {
                        mouse.lock().unwrap().push((now(), down));
                    }
                    if down && !*was {
                        let mut p = POINT { x: 0, y: 0 };
                        unsafe { GetCursorPos(&mut p) };
                        let (x, y, w, h) = window().unwrap_or((0, 0, 1, 1));
                        presses.lock().unwrap().push(Press { t: now(), key: name.clone(), at: ((p.x - x) as f32 / w as f32, (p.y - y) as f32 / h as f32) });
                    }
                    *was = down;
                }
                std::thread::sleep(Duration::from_millis(4));
            }
        });
        // The hotbar is gone while a reel is open, and names the rod when it isn't.
        scope.spawn(|| {
            let Some(reader) = Reader::new() else { return };
            while !over.load(Ordering::Relaxed) {
                let t = now();
                if let Some(f) = front().then(|| grab(hotbar::STRIP)).flatten() {
                    if let Ok(words) = reader.read(&f, hotbar::ZOOM) {
                        let there = hotbar::visible(&words);
                        bar.lock().unwrap().push((t, there));
                        if there {
                            let all = || names.iter().map(String::as_str);
                            let name = {
                                let slot = hotbar::first_slot(&f, &words);
                                hotbar::rod_in_hand(&f, &slot).map(|g| g.0.to_string()).or_else(|| hotbar::find_rod(&slot, all()).map(|(i, _)| names[i].clone()))
                            }.or_else(|| hotbar::unknown_rod(&f, &words, all()));
                            read.lock().unwrap().extend(name);
                        }
                    }
                }
                std::thread::sleep(Duration::from_millis(250));
            }
        });
        let (mut next_whole, mut next_picture) = (0.0, 0.0);
        while !stop.load(Ordering::Relaxed) && now() < longest {
            let t = now();
            if front() {
                let sharp = (1280.0 * (BAND[2] - BAND[0])) as usize;
                let (mut small, mut look) = (None, None);
                let checked = t >= next_whole;
                let band = if t >= next_whole {
                    next_whole = t + 0.12;
                    grab(whole).and_then(|f| {
                        (small, look) = (Some(f.sized(256)), auto.identify(&f, whole));
                        if t >= next_picture {
                            next_picture = t + 3.0;
                            r.pictures.extend(f.crop(whole, [0.0, 0.6, 1.0, 1.0]));
                        }
                        f.crop(whole, BAND)
                    })
                } else {
                    grab(BAND)
                };
                if let Some(band) = band {
                    r.shots.push(Shot { t, band: band.sized(sharp), small, look, checked, held: 0.0, reeling: None });
                }
                // Waiting for a bite can take long, and a few pictures of it are enough.
                let calm = bar.lock().unwrap().iter().rev().take_while(|b| b.1).last().map(|b| b.0);
                if let Some(from) = calm {
                    let mut last = -1.0;
                    r.shots.retain(|s| s.t < from || s.t > t - 1.0 || { let keep = s.t - last > 0.35; if keep { last = s.t } keep });
                }
                if r.shots.len() > 1600 {
                    r.shots.drain(..200);
                }
                if r.pictures.len() > 14 {
                    r.pictures.remove(0);
                }
            }
            std::thread::sleep(Duration::from_secs_f32((0.04 - (now() - t)).clamp(0.004, 0.04)));
        }
        over.store(true, Ordering::Relaxed);
    });
    r.presses = presses.into_inner().unwrap();
    let (mouse, bar, read) = (mouse.into_inner().unwrap(), bar.into_inner().unwrap(), read.into_inner().unwrap());
    // How long the button was down between two moments.
    let down = |a: f32, b: f32| -> f32 {
        let ends = mouse.iter().skip(1).map(|m| m.0).chain([f32::MAX]);
        mouse.iter().zip(ends).filter(|(m, _)| m.1).map(|(m, e)| (e.min(b) - m.0.max(a)).max(0.0)).sum()
    };
    let mut last = 0.0;
    for s in &mut r.shots {
        let from = f32::max(last, s.t - 0.2);
        s.held = (down(from, s.t) / (s.t - from).max(0.001)).min(1.0);
        last = s.t;
    }
    if !bar.is_empty() {
        for s in &mut r.shots {
            let before = bar.iter().rev().find(|b| b.0 <= s.t);
            let after = bar.iter().find(|b| b.0 > s.t);
            s.reeling = match (before, after) {
                (Some(a), Some(b)) if a.1 == b.1 => Some(!a.1),
                _ => None,
            };
        }
        // Around the start and the end of a reel it could be either.
        r.shots.retain(|s| s.reeling.is_some());
    }
    r.name = read.iter().max_by_key(|n| read.iter().filter(|m| m == n).count()).cloned();
    r
}

pub fn grab(region: Region) -> Option<Frame> {
    let (cx, cy, cw, ch) = client(roblox()?)?;
    let at = |v: f32, n: i32| (v.clamp(0.0, 1.0) * n as f32).round() as i32;
    let (x, y) = (at(region[0], cw), at(region[1], ch));
    let (w, h) = (at(region[2], cw) - x, at(region[3], ch) - y);
    if w <= 0 || h <= 0 {
        return None;
    }
    let mut data = vec![0u8; (w * h * 4) as usize];
    unsafe {
        let screen = GetDC(null_mut());
        let mem = CreateCompatibleDC(screen);
        let bmp = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(mem, bmp);
        let copied = BitBlt(mem, 0, 0, w, h, screen, cx + x, cy + y, SRCCOPY);
        SelectObject(mem, old);
        let mut info: BITMAPINFO = zeroed();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // top row first
            biPlanes: 1,
            biBitCount: 32,
            ..zeroed()
        };
        let lines = GetDIBits(mem, bmp, 0, h as u32, data.as_mut_ptr().cast(), &mut info, DIB_RGB_COLORS);
        DeleteObject(bmp);
        DeleteDC(mem);
        ReleaseDC(null_mut(), screen);
        if copied == 0 || lines == 0 {
            return None;
        }
    }
    Some(Frame { w: w as usize, h: h as usize, data })
}

pub fn key_down(vk: u16) -> bool {
    unsafe { GetAsyncKeyState(vk as i32) < 0 }
}

fn send(input: INPUT) {
    unsafe { SendInput(1, &input, size_of::<INPUT>() as i32) };
}

fn send_mouse(flags: MOUSE_EVENT_FLAGS, dx: i32) {
    let mi = MOUSEINPUT { dx, dy: 0, mouseData: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 };
    send(INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } });
}

fn send_key(scan: u16, up: bool) {
    let flags = KEYEVENTF_SCANCODE | if up { KEYEVENTF_KEYUP } else { 0 };
    let ki = KEYBDINPUT { wVk: 0, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 };
    send(INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } });
}

pub struct WinIo {
    start: Instant,
    down: bool,
    held: Vec<Key>,
    reader: Option<Reader>,
}

impl WinIo {
    pub fn new() -> Self {
        Self { start: Instant::now(), down: false, held: vec![], reader: Reader::new() }
    }
}

impl Default for WinIo {
    fn default() -> Self {
        Self::new()
    }
}

impl Io for WinIo {
    fn now(&self) -> f32 {
        self.start.elapsed().as_secs_f32()
    }
    fn sleep(&mut self, s: f32) {
        std::thread::sleep(Duration::from_secs_f32(s.max(0.0)));
    }
    fn focused(&self) -> bool {
        roblox().is_some_and(|h| h == unsafe { GetForegroundWindow() })
    }
    fn grab(&mut self, r: Region) -> Option<Frame> {
        grab(r)
    }
    fn mouse(&mut self, down: bool) {
        if down != self.down {
            self.down = down;
            send_mouse(if down { MOUSEEVENTF_LEFTDOWN } else { MOUSEEVENTF_LEFTUP }, 0);
        }
    }
    fn aim(&mut self, x: f32, y: f32) {
        if let Some((cx, cy, w, h)) = roblox().and_then(client) {
            unsafe { SetCursorPos(cx + (x * w as f32) as i32, cy + (y * h as f32) as i32) };
            // Roblox only notices the cursor after real movement.
            send_mouse(MOUSEEVENTF_MOVE, 1);
            send_mouse(MOUSEEVENTF_MOVE, -1);
        }
    }
    fn tap(&mut self, key: Key) {
        send_key(scan(key), false);
        self.sleep(0.015);
        send_key(scan(key), true);
    }
    fn read(&mut self, r: Region, zoom: usize) -> Option<(Frame, Vec<Word>)> {
        let frame = grab(r)?;
        let words = self.reader.as_ref()?.read(&frame, zoom).ok()?;
        Some((frame, words))
    }
    fn hold(&mut self, key: Key, down: bool) {
        if down != self.held.contains(&key) {
            if down { self.held.push(key) } else { self.held.retain(|k| *k != key) }
            send_key(scan(key), !down);
        }
    }
}

fn scan(key: Key) -> u16 {
    match key {
        Key::Nav => 0x2B, // the \ key
        Key::Enter => 0x1C,
        Key::Strike(StrikeKey::Shift) => 0x2A,
        Key::Strike(StrikeKey::Ctrl) => 0x1D,
        Key::Strike(StrikeKey::Alt) => 0x38,
        Key::Strike(StrikeKey::Space) => 0x39,
        Key::Strike(StrikeKey::F) => 0x21,
        Key::A => 0x1E,
        Key::D => 0x20,
        Key::Z => 0x2C,
        Key::One => 0x02,
        Key::Char(c) => match c {
            '1'..='9' => c as u16 - '1' as u16 + 2,
            '0' => 0x0B,
            _ => ["QWERTYUIOP", "ASDFGHJKL", "ZXCVBNM"].iter().zip([0x10, 0x1E, 0x2C])
                .find_map(|(row, first)| Some(row.find(c)? as u16 + first)).unwrap_or(0),
        },
    }
}

impl Drop for WinIo {
    fn drop(&mut self) {
        self.mouse(false);
        for k in std::mem::take(&mut self.held) {
            send_key(scan(k), true);
        }
    }
}
