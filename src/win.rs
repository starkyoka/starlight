//! Screen capture and ordinary mouse/keyboard input. Never opens the Roblox process.
use crate::{engine::{Io, Key}, profile::{Region, StrikeKey}, vision::Frame};
use std::{mem::{size_of, zeroed}, ptr::{null, null_mut}, time::{Duration, Instant}};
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
}

impl WinIo {
    pub fn new() -> Self {
        Self { start: Instant::now(), down: false, held: vec![] }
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
