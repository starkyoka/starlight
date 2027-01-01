use crate::{
    controller::Controller,
    profile::{Profile, ReelStyle, Region, ShakeMode, StrikeKey},
    special::{Metronome, Notes, Slashes, Strike, Zodiac, Zones},
    vision::{detect, find_shake, Detection, Frame},
};
use std::sync::{atomic::{AtomicBool, Ordering}, Mutex};

pub const SHAKE_AREA: Region = [0.215, 0.07, 0.785, 0.745];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Key {
    Nav,
    Enter,
    Strike(StrikeKey),
    A,
    D,
    Z,
}

/// Screen, input and clock. Tests swap in a simulated game.
pub trait Io {
    fn now(&self) -> f32;
    fn sleep(&mut self, seconds: f32);
    fn focused(&self) -> bool;
    fn grab(&mut self, r: Region) -> Option<Frame>;
    fn mouse(&mut self, down: bool);
    fn aim(&mut self, x: f32, y: f32);
    fn tap(&mut self, key: Key);
    fn hold(&mut self, key: Key, down: bool);
}

#[derive(Default, Clone)]
pub struct Status {
    pub phase: &'static str,
    pub casts: u32,
    pub reels: u32,
    pub timeouts: u32,
    pub strikes: u32,
    pub clicks: u32,
    /// Progress of the rod's own mechanic: done, out of.
    pub ticks: Option<(u8, u8)>,
    pub strip: Frame,
    pub detection: Detection,
}

pub enum Halt {
    Stopped,
    LostFocus,
}

/// Anything that plays on its own: repeats `cycle` until stopped, pauses while
/// Roblox isn't in front, and always lets go of the mouse and keys.
pub trait Macro {
    type I: Io;
    fn io(&mut self) -> &mut Self::I;
    fn stop(&self) -> &AtomicBool;
    fn status(&self) -> &Mutex<Status>;
    fn cycle(&mut self) -> Result<(), Halt>;

    fn run(&mut self) {
        loop {
            match self.cycle() {
                Ok(()) => {}
                Err(Halt::Stopped) => break,
                Err(Halt::LostFocus) => {
                    self.let_go();
                    self.phase("Paused: click into Roblox");
                    while !self.io().focused() && !self.stop().load(Ordering::Relaxed) {
                        self.io().sleep(0.1);
                    }
                }
            }
        }
        self.let_go();
        self.phase("Stopped");
    }

    fn let_go(&mut self) {
        self.io().mouse(false);
        self.io().hold(Key::A, false);
        self.io().hold(Key::D, false);
    }

    fn phase(&self, phase: &'static str) {
        self.status().lock().unwrap().phase = phase;
    }

    fn guard(&mut self) -> Result<(), Halt> {
        if self.stop().load(Ordering::Relaxed) {
            Err(Halt::Stopped)
        } else if !self.io().focused() {
            Err(Halt::LostFocus)
        } else {
            Ok(())
        }
    }

    fn wait(&mut self, seconds: f32) -> Result<(), Halt> {
        let end = self.io().now() + seconds;
        loop {
            self.guard()?;
            let left = end - self.io().now();
            if left <= 0.0 {
                return Ok(());
            }
            self.io().sleep(left.min(0.02));
        }
    }
}

pub struct Engine<'a, I: Io> {
    pub io: I,
    pub profile: Profile,
    pub stop: &'a AtomicBool,
    pub status: &'a Mutex<Status>,
    metronome: Option<Metronome>,
}

impl<'a, I: Io> Engine<'a, I> {
    pub fn new(io: I, profile: Profile, stop: &'a AtomicBool, status: &'a Mutex<Status>) -> Self {
        let metronome = (profile.reel_style == ReelStyle::Lullaby).then(|| Metronome::new(profile.melody));
        Self { io, profile, stop, status, metronome }
    }

    /// The one area captured per frame, covering everything the rod needs.
    fn view(&self) -> Region {
        let p = &self.profile;
        let extra = match p.reel_style {
            ReelStyle::Standard | ReelStyle::Fabulous => None,
            ReelStyle::Stellarwave => Some(Zodiac::VIEW),
            ReelStyle::BlackFairy => Some(Strike::VIEW),
            ReelStyle::Pinion => Some(Notes::VIEW),
            ReelStyle::Noiseform => Some(Zones::VIEW),
            ReelStyle::Lullaby => Some(Metronome::VIEW),
        };
        [p.bar_track, p.fish_track, p.fish_alt, p.bar_also.as_ref().map(|b| b.0), extra].into_iter().flatten().fold(p.track, |a, b| {
            [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
        })
    }

    fn look(&mut self) -> (Frame, Detection) {
        let view = self.view();
        let Some(frame) = self.io.grab(view) else { return Default::default() };
        let detection = if self.profile.reel_style == ReelStyle::Lullaby {
            Detection::default()
        } else {
            detect(&frame, view, &self.profile)
        };
        let mut s = self.status.lock().unwrap();
        s.strip = frame.crop(view, self.profile.track).unwrap_or_default();
        s.detection = detection;
        drop(s);
        (frame, detection)
    }

    fn reel_open(&mut self) -> bool {
        let (frame, d) = self.look();
        match &self.metronome {
            Some(m) => m.active(&frame, self.view()),
            None => d.complete(),
        }
    }

    /// True once the reel is on screen.
    fn shake(&mut self) -> Result<bool, Halt> {
        self.phase("Shaking");
        let end = self.io.now() + self.profile.shake_timeout;
        if self.profile.shake_mode == ShakeMode::Navigation {
            self.io.tap(Key::Nav);
        }
        let mut seen = 0;
        while self.io.now() < end {
            self.guard()?;
            seen = if self.reel_open() { seen + 1 } else { 0 };
            if seen >= 3 {
                return Ok(true);
            }
            // Stop pressing as soon as the reel might be open.
            if seen == 0 {
                match self.profile.shake_mode {
                    ShakeMode::Navigation => self.io.tap(Key::Enter),
                    ShakeMode::Click => self.click_shake()?,
                    ShakeMode::Wait => {}
                }
                self.wait(self.profile.shake_interval)?;
            } else {
                self.io.sleep(0.01);
            }
        }
        Ok(false)
    }

    fn click_shake(&mut self) -> Result<(), Halt> {
        let Some((x, y)) = self.io.grab(SHAKE_AREA).and_then(|f| find_shake(&f)) else { return Ok(()) };
        let a = SHAKE_AREA;
        self.io.aim(a[0] + x * (a[2] - a[0]), a[1] + y * (a[3] - a[1]));
        self.wait(0.02)?;
        self.io.mouse(true);
        self.wait(0.02)?;
        self.io.mouse(false);
        Ok(())
    }

    fn reel(&mut self) -> Result<(), Halt> {
        self.phase("Reeling");
        let mut control = Controller::default();
        let style = self.profile.reel_style;
        let mut strike = (style == ReelStyle::BlackFairy).then(|| Strike::new(self.profile.strike_key));
        let mut slashes = (style == ReelStyle::Fabulous).then(Slashes::default);
        let mut zodiac = (style == ReelStyle::Stellarwave).then(Zodiac::new);
        let mut notes = (style == ReelStyle::Pinion).then(Notes::default);
        let mut zones = (style == ReelStyle::Noiseform).then(Zones::default);
        let mut click_at = None;
        let mut tries = 0;
        let view = self.view();
        let start = self.io.now();
        let (mut bar_seen, mut any_seen) = (start, start);
        loop {
            self.guard()?;
            let (frame, d) = self.look();
            let now = self.io.now();
            if d.bar.is_some() {
                bar_seen = now;
            }
            if d.bar.is_some() || d.fish.is_some() {
                any_seen = now;
            }
            if now - any_seen > 0.7 || now - bar_seen > 1.5 {
                break;
            }
            if now - start > self.profile.reel_timeout {
                self.io.mouse(false);
                self.status.lock().unwrap().timeouts += 1;
                return Ok(());
            }
            let mut goal = None;
            if let Some(n) = &mut notes {
                let before = n.caught;
                goal = n.update(now, &frame, view, self.profile.track, d);
                self.status.lock().unwrap().clicks += n.caught - before;
            }
            if let Some(z) = &mut zones {
                let before = z.hits;
                goal = z.update(now, &frame, view, d);
                self.status.lock().unwrap().clicks += z.hits - before;
            }
            let hold = control.update(now, d, goal, &self.profile);
            // Focus can change during the capture; never click another window.
            self.guard()?;
            self.io.mouse(hold);
            if strike.as_mut().is_some_and(|s| s.update(now, &frame, view)) {
                self.io.tap(Key::Strike(self.profile.strike_key));
                self.status.lock().unwrap().strikes += 1;
            }
            if let Some(s) = &mut slashes {
                s.update(now, &frame, view, self.profile.track, d);
                self.status.lock().unwrap().ticks = Some((s.count, 3));
            }
            if let Some(z) = &mut zodiac {
                if click_at.is_some_and(|t| now >= t) {
                    // A full click, long enough for the game to see each half of
                    // it, then the cursor leaves: a sign under it can't be read.
                    click_at = None;
                    for down in [false, true, false] {
                        self.guard()?;
                        self.io.mouse(down);
                        self.io.sleep(0.034);
                    }
                    self.io.aim(0.5, 0.4);
                    self.status.lock().unwrap().clicks += 1;
                } else if let (None, Some(k)) = (click_at, z.update(now, &frame, view)) {
                    let (x, y) = Zodiac::slot(k);
                    // If a click didn't take, the next one lands a little elsewhere.
                    let off = [0.0, 0.006, -0.006][tries % 3];
                    tries += 1;
                    self.io.aim(x + off * 0.5, y + off);
                    click_at = Some(now + 0.06);
                }
                self.status.lock().unwrap().ticks = Some((z.lit, 12));
            }
            self.io.sleep(0.004);
        }
        self.io.mouse(false);
        self.status.lock().unwrap().reels += 1;
        Ok(())
    }

    fn lullaby(&mut self) -> Result<(), Halt> {
        self.phase("Playing melody");
        let (start, view) = (self.io.now(), self.view());
        let mut seen = start;
        while self.io.now() - seen < 0.2 {
            self.guard()?;
            if self.io.now() - start > self.profile.reel_timeout {
                self.status.lock().unwrap().timeouts += 1;
                return Ok(());
            }
            let (frame, _) = self.look();
            let now = self.io.now();
            let m = self.metronome.as_mut().expect("set for this reel style");
            if m.active(&frame, view) {
                seen = now;
                for _ in 0..m.update(&frame, view) {
                    self.guard()?;
                    self.io.mouse(true);
                    self.io.mouse(false);
                    self.status.lock().unwrap().clicks += 1;
                }
            }
            self.io.sleep(0.004);
        }
        self.status.lock().unwrap().reels += 1;
        Ok(())
    }
}

impl<I: Io> Macro for Engine<'_, I> {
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
        // After a pause the reel may already be open, so don't cast over it.
        if !self.reel_open() {
            self.phase("Casting");
            self.io.aim(0.5, 0.4);
            self.wait(0.1)?;
            self.io.mouse(true);
            self.wait(self.profile.cast_hold)?;
            self.io.mouse(false);
            self.status.lock().unwrap().casts += 1;
            self.wait(self.profile.bobber_wait)?;
            if !self.shake()? {
                self.status.lock().unwrap().timeouts += 1;
                return Ok(());
            }
        }
        match self.profile.reel_style {
            ReelStyle::Lullaby => self.lullaby()?,
            _ => self.reel()?,
        }
        self.phase("Waiting to recast");
        self.wait(self.profile.after_reel_wait)
    }
}
