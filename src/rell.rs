//! Macros for RELL Seas, built from its trailers before the game is out.
//! Positions and colors were measured in "RELL Seas: The Movie 3" and
//! "Real Movie 3". Nothing here has been tried in the real game.
use crate::{
    engine::{Halt, Io, Key, Macro, Status},
    profile::{Region, Rgb},
    vision::{Detection, Frame},
};
use serde::{Deserialize, Serialize};
use std::{f32::consts::TAU, sync::{atomic::AtomicBool, Mutex}};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Activity {
    #[default]
    Fishing,
    Cooking,
    Lockpick,
    Slicer,
    Gather,
}

/// How the food comes off the heat. The trailers don't show the button.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum TakeOut {
    #[default]
    Click,
    Z,
}

fn red(c: Rgb) -> bool {
    let [r, g, b] = c.map(i32::from);
    r > 160 && r - g > 75 && r - b > 75
}

/// The mint of a lit key. Grass and leaves have less blue.
fn mint(c: Rgb) -> bool {
    let [r, g, b] = c.map(i32::from);
    g > 180 && g - r > 70 && g - b > 25 && b > 120
}

/// The share of `area` whose pixels pass, where `f` covers `have` of the window.
fn share(f: &Frame, have: Region, area: Region, test: impl Fn(Rgb) -> bool) -> f32 {
    let Some(c) = f.crop(have, area) else { return 0.0 };
    let hits = (0..c.h).flat_map(|y| (0..c.w).map(move |x| (x, y))).filter(|&(x, y)| test(c.rgb(x, y))).count();
    hits as f32 / (c.w * c.h) as f32
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Lamp {
    #[default]
    Off,
    Green,
    Red,
}

/// The fishing bar: what A, the reel button and D are asking for.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Meter {
    pub open: bool,
    pub a: Lamp,
    pub reel: Lamp,
    pub d: Lamp,
    /// How full the cast power and the line are, 0 to 1.
    pub power: f32,
    pub line: f32,
    pub fish: Option<f32>,
}

impl Meter {
    pub const VIEW: Region = [0.32, 0.745, 0.70, 0.92];
    /// The part of the bar that the gold ends don't cover.
    const BAR: Region = [0.378, 0.891, 0.626, 0.902];

    pub fn read(f: &Frame, have: Region) -> Self {
        let lamp = |x: f32, y: f32, w: f32, h: f32| {
            let area = [x - w, y - h, x + w, y + h];
            let (g, r) = (share(f, have, area, mint), share(f, have, area, red));
            if g.max(r) < 0.04 { Lamp::Off } else if g > r { Lamp::Green } else { Lamp::Red }
        };
        let mut m = Meter { a: lamp(0.342, 0.801, 0.016, 0.032), reel: lamp(0.502, 0.775, 0.012, 0.027), d: lamp(0.677, 0.801, 0.016, 0.032), ..Default::default() };
        let Some(bar) = f.crop(have, Self::BAR) else { return m };
        // Each column is line (blue), power (yellow), empty (dark teal) or something else.
        let col = |x: usize| {
            let mut n = [0; 4];
            for y in 0..bar.h {
                let [r, g, b] = bar.rgb(x, y).map(i32::from);
                n[if b > 170 && b - r > 90 { 0 } else if r > 190 && g > 130 && b < 70 { 1 } else if r < 45 && (30..100).contains(&g) && (g - b).abs() < 22 { 2 } else { 3 }] += 1;
            }
            (0..4).max_by_key(|&i| n[i]).unwrap()
        };
        let cols: Vec<usize> = (0..bar.w).map(col).collect();
        let part = |k| cols.iter().filter(|&&c| c == k).count() as f32 / bar.w as f32;
        (m.line, m.power) = (part(0), part(1));
        // The reel button is lit the whole time, which the sea behind never is.
        m.open = m.reel != Lamp::Off && m.line + m.power + part(2) > 0.8;
        if m.open && m.line > 0.8 {
            // The fish is what interrupts a full line.
            let odd: Vec<usize> = cols.iter().enumerate().filter(|c| *c.1 != 0).map(|c| c.0).collect();
            if odd.len() as f32 > bar.w as f32 * 0.012 {
                m.fish = Some(odd[odd.len() / 2] as f32 / bar.w as f32);
            }
        }
        m
    }
}

/// How done the food is, from the curved gauge: None without a gauge, else the
/// green share of its colored part.
pub fn doneness(f: &Frame) -> Option<f32> {
    let (mut green, mut all) = (0u32, 0u32);
    for p in f.data.chunks_exact(4) {
        let (r, g, b) = (p[2], p[1], p[0]);
        if b < 70 {
            let done = g > 170 && r < 120;
            green += done as u32;
            all += (done || (r > 215 && g < 70) || (r > 110 && g > 70 && r as u32 + g as u32 > 240)) as u32;
        }
    }
    (all as usize * 50 > f.w * f.h).then(|| green as f32 / all as f32)
}

pub const GAUGE: Region = [0.34, 0.74, 0.66, 0.96];
/// The trailer takes its food out at about this much green.
const DONE: f32 = 0.6;

/// The five-pin lock. A set pin loses its number.
pub struct Lock;

impl Lock {
    pub const VIEW: Region = [0.43, 0.46, 0.57, 0.54];

    pub fn pin(i: usize) -> (f32, f32) {
        (0.4515 + 0.0243 * i as f32, 0.497)
    }

    /// Which numbers are still showing.
    pub fn read(f: &Frame, have: Region) -> [bool; 5] {
        std::array::from_fn(|i| {
            let (x, y) = Self::pin(i);
            let white = |c: Rgb| *c.iter().min().unwrap() > 215 && c.iter().max().unwrap() - c.iter().min().unwrap() < 28;
            (0.03..0.5).contains(&share(f, have, [x - 0.008, y - 0.026, x + 0.008, y + 0.026], white))
        })
    }
}

/// Finds the order of the pins. A wrong one drops them all, so it goes through
/// the part it knows again and then tries the next number.
#[derive(Default, Debug)]
pub struct Solver {
    known: Vec<usize>,
    wrong: Vec<usize>,
    set: usize,
}

impl Solver {
    pub fn next(&mut self) -> usize {
        if let Some(&k) = self.known.get(self.set) {
            return k;
        }
        let left = |s: &Self| (0..5).find(|i| !s.known.contains(i) && !s.wrong.contains(i));
        left(self).unwrap_or_else(|| {
            // Everything "failed", so a click must have been missed.
            self.wrong.clear();
            left(self).unwrap_or(0)
        })
    }

    pub fn tell(&mut self, pin: usize, good: bool) {
        if good {
            if self.set == self.known.len() {
                self.known.push(pin);
                self.wrong.clear();
            }
            self.set += 1;
        } else {
            if self.set < self.known.len() {
                self.known.truncate(self.set);
                self.wrong.clear();
            }
            self.wrong.push(pin);
            self.set = 0;
        }
    }
}

pub struct Rell<'a, I: Io> {
    pub io: I,
    pub activity: Activity,
    pub take_out: TakeOut,
    pub stop: &'a AtomicBool,
    pub status: &'a Mutex<Status>,
}

impl<I: Io> Rell<'_, I> {
    fn meter(&mut self) -> Meter {
        let Some(f) = self.io.grab(Meter::VIEW) else { return Meter::default() };
        let m = Meter::read(&f, Meter::VIEW);
        let fill = m.line.max(m.power);
        self.status.lock().unwrap().detection = if m.open {
            Detection { bar: Some((0.0, fill)), fish: Some(m.fish.unwrap_or(fill)) }
        } else {
            Detection::default()
        };
        m
    }

    fn click(&mut self) -> Result<(), Halt> {
        self.guard()?;
        self.io.mouse(true);
        self.io.sleep(0.04);
        self.io.mouse(false);
        self.status.lock().unwrap().clicks += 1;
        Ok(())
    }

    fn fishing(&mut self) -> Result<(), Halt> {
        let m = self.meter();
        // After a pause the line may already be out.
        if !m.open || m.line == 0.0 {
            self.phase("Casting");
            self.io.aim(0.5, 0.4);
            self.wait(0.15)?;
            self.io.mouse(true);
            let from = self.io.now();
            while self.io.now() - from < 2.5 && self.meter().power < 0.97 {
                self.guard()?;
                self.io.sleep(0.004);
            }
            self.io.mouse(false);
            self.status.lock().unwrap().casts += 1;
            self.phase("Waiting for the line");
            let from = self.io.now();
            loop {
                self.guard()?;
                let m = self.meter();
                if m.open && m.line > 0.0 {
                    break;
                }
                if self.io.now() - from > 6.0 {
                    self.status.lock().unwrap().timeouts += 1;
                    return Ok(());
                }
                self.io.sleep(0.02);
            }
        }
        let start = self.io.now();
        let (mut seen, mut pressed, mut fought) = (start, start, false);
        loop {
            let m = self.meter();
            let now = self.io.now();
            self.guard()?;
            if m.open {
                seen = now;
            } else if now - seen > 0.8 {
                break;
            }
            if now - start > 180.0 {
                self.let_go();
                self.status.lock().unwrap().timeouts += 1;
                return Ok(());
            }
            let fight = m.a != Lamp::Off || m.d != Lamp::Off;
            if fight && !fought {
                fought = true;
                self.phase("Catching");
            } else if !fought {
                self.phase("Luring");
            }
            self.io.hold(Key::A, m.a == Lamp::Green);
            self.io.hold(Key::D, m.d == Lamp::Green);
            // Reeling might be a hold or clicks, so this is a hold that lets go
            // for a moment every so often.
            if m.reel != Lamp::Green {
                self.io.mouse(false);
            } else if now - pressed > 0.6 {
                self.io.mouse(false);
                pressed = now;
            } else {
                self.io.mouse(true);
            }
            self.io.sleep(0.01);
        }
        self.let_go();
        if fought {
            self.status.lock().unwrap().reels += 1;
        }
        self.phase("Waiting to recast");
        self.wait(1.5)
    }

    fn cooking(&mut self) -> Result<(), Halt> {
        self.guard()?;
        let done = self.io.grab(GAUGE).and_then(|f| doneness(&f));
        self.status.lock().unwrap().detection = match done {
            Some(d) => Detection { bar: Some((DONE, 1.0)), fish: Some(d) },
            None => Detection::default(),
        };
        self.phase(if done.is_some() { "Cooking" } else { "Waiting for food" });
        if done.is_some_and(|d| d >= DONE) {
            match self.take_out {
                TakeOut::Click => self.click()?,
                TakeOut::Z => self.io.tap(Key::Z),
            }
            self.status.lock().unwrap().reels += 1;
            // Once per dish: wait until this gauge is gone or starts over.
            let from = self.io.now();
            while self.io.now() - from < 4.0 {
                if self.io.grab(GAUGE).and_then(|f| doneness(&f)).is_none_or(|d| d < DONE * 0.5) {
                    break;
                }
                self.wait(0.05)?;
            }
        }
        self.wait(0.03)
    }

    fn pins(&mut self) -> [bool; 5] {
        self.io.grab(Lock::VIEW).map_or([false; 5], |f| Lock::read(&f, Lock::VIEW))
    }

    fn lockpick(&mut self) -> Result<(), Halt> {
        self.phase("Waiting for a lock");
        self.status.lock().unwrap().ticks = Some((0, 5));
        while self.pins() != [true; 5] {
            self.wait(0.05)?;
        }
        self.phase("Picking the lock");
        let (mut solver, start) = (Solver::default(), self.io.now());
        while self.io.now() - start < 60.0 {
            let pin = solver.next();
            let (x, y) = Lock::pin(pin);
            self.guard()?;
            self.io.aim(x, y);
            self.wait(0.05)?;
            self.click()?;
            // The hand is white too, so it can't stay on the numbers.
            self.io.aim(x, 0.62);
            let from = self.io.now();
            let good = loop {
                self.wait(0.04)?;
                let up = self.pins();
                let count = up.iter().filter(|u| !**u).count();
                if !up[pin] && count > solver.set {
                    break true;
                }
                if self.io.now() - from > 0.5 || (solver.set > 0 && count == 0) {
                    break false;
                }
            };
            solver.tell(pin, good);
            self.status.lock().unwrap().ticks = Some((solver.set as u8, 5));
            if solver.set == 5 {
                self.status.lock().unwrap().reels += 1;
                break;
            }
            self.wait(0.1)?;
        }
        self.phase("Lock done");
        self.wait(2.0)
    }

    /// Swings the blade across the food in big loops with the button held.
    fn slicer(&mut self) -> Result<(), Halt> {
        self.phase("Slicing");
        let t = self.io.now();
        self.guard()?;
        self.io.aim(0.5 + 0.24 * (t * TAU * 1.3).sin(), 0.46 + 0.2 * (t * TAU * 0.47).sin());
        self.io.mouse(true);
        self.wait(0.008)
    }

    fn gather(&mut self) -> Result<(), Halt> {
        self.phase("Swinging");
        self.click()?;
        self.wait(0.41)
    }
}

impl<I: Io> Macro for Rell<'_, I> {
    type I = I;
    fn io(&mut self) -> &mut I {
        &mut self.io
    }
    fn stop(&self) -> &AtomicBool {
        self.stop
    }
    fn status(&self) -> &Mutex<Status> {
        self.status
    }
    fn cycle(&mut self) -> Result<(), Halt> {
        self.guard()?;
        match self.activity {
            Activity::Fishing => self.fishing(),
            Activity::Cooking => self.cooking(),
            Activity::Lockpick => self.lockpick(),
            Activity::Slicer => self.slicer(),
            Activity::Gather => self.gather(),
        }
    }
}
