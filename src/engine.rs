use crate::{
    album,
    auto::{self, Arc, Auto},
    controller::Controller,
    dream::{Reader, Steer},
    hotbar::{self, Word},
    learn::{agrees, learn_as, Learned, Recording, Shot, BAND},
    profile::{Act, Extra, Profile, ReelStyle, Region, ShakeMode, StrikeKey},
    special::{avoid, meter, Charge, Goal, Metronome, Things, METER, Notes, Slashes, Strike, Zodiac, Zones},
    vision::{detect, find_shake, Detection, Frame},
    wiki::{self, Facts},
};
use std::{sync::{atomic::{AtomicBool, Ordering}, Mutex}, thread::JoinHandle};

pub const SHAKE_AREA: Region = [0.215, 0.07, 0.785, 0.745];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Key {
    Nav,
    Enter,
    Strike(StrikeKey),
    A,
    D,
    Z,
    /// The first hotbar slot.
    One,
    /// A capital letter or a digit.
    Char(char),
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
    /// Reads the text in part of the window. None if reading isn't possible.
    fn read(&mut self, _: Region, _zoom: usize) -> Option<(Frame, Vec<Word>)> {
        None
    }
    /// Time goes on while this thread is busy. Not so in a simulated game.
    fn real_time(&self) -> bool {
        true
    }
}

/// What came of learning a rod, and a few pictures for setting it up by hand.
pub struct Made {
    pub name: String,
    pub result: Result<Learned, String>,
    pub pictures: Vec<Frame>,
}

#[derive(Default, Clone)]
pub struct Status {
    /// The new rod that is being learned.
    pub learning: Option<String>,
    pub made: Option<std::sync::Arc<Made>>,
    pub phase: &'static str,
    pub casts: u32,
    pub reels: u32,
    pub timeouts: u32,
    pub strikes: u32,
    pub clicks: u32,
    /// Progress of the rod's own mechanic: done, out of.
    pub ticks: Option<(u8, u8)>,
    /// The rod that was recognised.
    pub rod: Option<String>,
    /// What the hotbar says when it's no rod we have.
    pub unknown: Option<String>,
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

fn named_key(s: &str) -> Option<Key> {
    Some(match s {
        "SHIFT" => Key::Strike(StrikeKey::Shift),
        "CTRL" => Key::Strike(StrikeKey::Ctrl),
        "ALT" => Key::Strike(StrikeKey::Alt),
        "SPACE" => Key::Strike(StrikeKey::Space),
        _ => Key::Char(s.chars().next().filter(|c| s.len() == 1 && (c.is_ascii_uppercase() || c.is_ascii_digit()))?),
    })
}

/// Follows a rod's extras. Each acts once when its color appears, not while it stays.
#[derive(Default)]
struct Watch(Vec<(bool, f32)>);

impl Watch {
    /// What to do now and where, and where the bar should go.
    fn update(&mut self, now: f32, f: &Frame, have: Region, p: &Profile) -> (Vec<(Act, f32, f32)>, Option<Goal>) {
        self.0.resize(p.extras.len(), (false, -9.0));
        let (mut acts, mut goal) = (vec![], None);
        for (e, (shown, last)) in p.extras.iter().zip(&mut self.0) {
            let at = Self::find(f, have, e);
            if let (Some((x, y)), false) = (at, *shown && e.act != Act::BarTo) {
                if e.act == Act::BarTo {
                    let at = (x - p.track[0]) / (p.track[2] - p.track[0]);
                    goal = goal.or(Some(Goal { at: at.clamp(0.0, 1.0), slack: 0.6, firm: false }));
                } else if now - *last >= e.pause {
                    *last = now;
                    acts.push((e.act.clone(), x, y));
                }
            }
            *shown = at.is_some();
        }
        (acts, goal)
    }

    /// The middle of the color, as fractions of the window.
    fn find(f: &Frame, have: Region, e: &Extra) -> Option<(f32, f32)> {
        let s = f.crop(have, e.watch)?;
        let (mut n, mut sx, mut sy, mut all) = (0usize, 0usize, 0usize, 0usize);
        for y in (0..s.h).step_by(3) {
            for x in (0..s.w).step_by(3) {
                all += 1;
                let c = s.rgb(x, y);
                if e.colors.iter().any(|q| (0..3).all(|i| c[i].abs_diff(q[i]) <= e.tolerance)) {
                    (n, sx, sy) = (n + 1, sx + x, sy + y);
                }
            }
        }
        let w = e.watch;
        (n > 2 && n as f32 >= all as f32 * e.share).then(|| {
            let (x, y) = (sx as f32 / n as f32 / s.w as f32, sy as f32 / n as f32 / s.h as f32);
            (w[0] + x * (w[2] - w[0]), w[1] + y * (w[3] - w[1]))
        })
    }
}

pub struct Engine<'a, I: Io> {
    pub io: I,
    pub profile: Profile,
    pub stop: &'a AtomicBool,
    pub status: &'a Mutex<Status>,
    metronome: Option<Metronome>,
    auto: Option<Auto>,
    /// Every rod whose name may be in the hotbar.
    rods: Vec<Profile>,
    /// The hotbar said which rod this is, so its looks don't matter.
    named: bool,
    /// New rods to fish with anyway.
    ignored: Vec<String>,
    /// UI navigation was switched on for a shake that never finished.
    nav_on: bool,
    /// The rod seen in the last frames and how many times in a row.
    sighting: (Option<usize>, u32),
    /// Learn the rod in hand even if there's a macro for it. Holds a name in case it can't be read.
    relearn: Option<String>,
    study: Option<Study>,
    dream: Reader,
    /// Its bar goes against its own arrow here, as seen in an earlier reel.
    dream_old: bool,
    /// The name of the rod in hand, as the game writes it.
    hand: String,
    /// A rod whose bar or fish was hardly seen in the last reel.
    poor: Option<String>,
    /// Rods that had pictures of a reel saved.
    shown: Vec<String>,
}

/// Everything seen so far of a rod that's being learned.
struct Study {
    name: String,
    seen: Recording,
    /// Good enough to play with for now.
    best: Option<Profile>,
    casts: u32,
    why: String,
    /// Pictures to check the result with.
    proof: Vec<(f32, Frame)>,
}

impl<'a, I: Io> Engine<'a, I> {
    pub fn new(io: I, profile: Profile, stop: &'a AtomicBool, status: &'a Mutex<Status>) -> Self {
        let profile = crate::profile::with_own_player(profile);
        let metronome = (profile.reel_style == ReelStyle::Lullaby).then(|| Metronome::new(profile.melody));
        Self { io, profile, stop, status, metronome, auto: None, rods: vec![], named: false, ignored: vec![], nav_on: false, sighting: (None, 0), relearn: None, study: None, dream: Reader::default(), dream_old: false, hand: String::new(), poor: None, shown: vec![] }
    }

    /// Read the rod from the hotbar before every cast instead of trusting the
    /// chosen one. If its name can't be read, go by how a built-in reel looks.
    pub fn with_auto(mut self, builtin: Vec<Profile>, custom: Vec<Profile>) -> Self {
        let trust = |p: Profile| Profile { trusted: true, ..p };
        let builtin: Vec<Profile> = builtin.into_iter().map(trust).collect();
        self.profile.trusted = builtin.iter().any(|p| p.name == self.profile.name);
        self.auto = Some(Auto::new(builtin.clone()));
        let custom: Vec<Profile> = custom.into_iter().map(crate::profile::with_own_player).collect();
        self.rods = [custom, builtin].concat();
        self
    }

    /// Don't stop for these new rods.
    pub fn ignoring(mut self, names: Vec<String>) -> Self {
        self.ignored = names;
        self
    }

    /// Learn the rod in hand, and call it this if its name can't be read.
    pub fn learning(mut self, name: String) -> Self {
        self.relearn = Some(name);
        self
    }

    /// What's known about this rod besides its looks. Asks the wiki once, without waiting for it.
    fn facts(&self, name: &str) -> Facts {
        if self.io.real_time() && self.auto.is_some() {
            wiki::look_up(name);
        }
        wiki::known(name).unwrap_or_default()
    }

    fn become_rod(&mut self, rod: Profile) {
        if rod.name != self.profile.name {
            let (strike_key, melody) = (self.profile.strike_key, self.profile.melody);
            self.profile = Profile { strike_key, melody, ..rod };
            self.metronome = auto::is_lullaby(&self.profile).then(|| Metronome::new(melody));
        }
        self.status.lock().unwrap().rod = Some(self.profile.name.clone());
        self.facts(&self.profile.name.clone());
    }

    /// Looks once. Returns whether a reel might be open, and whether that's certain.
    fn spot(&mut self) -> (bool, bool) {
        let Some(auto) = self.auto.as_ref().filter(|_| !self.named) else {
            let open = self.reel_open();
            self.sighting.1 = if open { self.sighting.1 + 1 } else { 0 };
            return (open, self.sighting.1 >= 3);
        };
        let view = auto.view();
        let found = self.io.grab(view).and_then(|f| auto.identify(&f, view));
        // A rod Auto doesn't know, such as a custom one, still works when it's chosen.
        let open = found.is_some() || self.reel_open();
        self.sighting = match (open, self.sighting) {
            (false, _) => (None, 0),
            (true, (last, n)) if last == found => (found, n + 1),
            _ => (found, 1),
        };
        let sure = self.sighting.1 >= if found.is_some() { 5 } else { 15 };
        if let (true, Some(i), Some(auto)) = (sure, found, &self.auto) {
            // Rods that look the same play the same, so keep the chosen one.
            let rod = auto.rods[i].clone();
            // Dreambreaker and bars that change color are as white as a plain bar, so a white one is still it if it was in hand.
            let white = (self.profile.reel_style == ReelStyle::Dreambreaker || self.profile.block.is_some()) && rod.reel_style == ReelStyle::Standard && rod.bar_colors.iter().any(|c| c.iter().all(|v| *v > 225));
            if white || auto::same_look(&rod, &self.profile) { self.become_rod(self.profile.clone()) } else { self.become_rod(rod) }
        }
        (open, sure)
    }

    /// A reel that is already open, for example after a pause.
    fn already_open(&mut self) -> Result<bool, Halt> {
        self.sighting = (None, 0);
        if self.auto.is_none() || self.named {
            return Ok(self.reel_open());
        }
        loop {
            self.guard()?;
            match self.spot() {
                (false, _) => return Ok(false),
                (_, true) => return Ok(true),
                _ => self.io.sleep(0.01),
            }
        }
    }

    fn bag_open(&mut self) -> bool {
        self.auto.is_some() && self.io.read(hotbar::WINDOW, 1).is_some_and(|(_, words)| hotbar::bag_open(&words))
    }

    /// The hotbar is there, so no reel is open whatever the colors say.
    fn hotbar_up(&mut self) -> bool {
        self.auto.is_some() && self.io.read(hotbar::STRIP, hotbar::ZOOM).is_some_and(|(_, words)| hotbar::visible(&words))
    }

    /// Lets go and waits until the equipment bag has been closed.
    fn wait_for_bag(&mut self) -> Result<(), Halt> {
        self.let_go();
        self.phase("Paused: your bag is open");
        let mut closed = 0;
        while closed < 2 {
            self.wait(0.25)?;
            closed = if self.bag_open() { 0 } else { closed + 1 };
        }
        // The hotbar needs a moment to show the new rod.
        self.wait(0.4)
    }

    /// Reads the rod's name, and takes the rod back in hand if another tool is held.
    fn read_rod(&mut self) -> Result<(), Halt> {
        if self.auto.is_none() {
            return Ok(());
        }
        // The hotbar slides back in after a reel.
        let mut strange: Vec<String> = vec![];
        for n in 0..8 {
            self.guard()?;
            // Some names only read well at another size.
            let Some((frame, words)) = self.io.read(hotbar::STRIP, hotbar::ZOOM + n / 4) else { break };
            let ours = || self.rods.iter().map(|r| r.name.as_str());
            // Only the first slot is the rod's.
            let slot = hotbar::first_slot(&frame, &words);
            let game = hotbar::rod_in_hand(&frame, &slot);
            let found = match game {
                Some((name, x)) => hotbar::same_rod(name, ours()).map(|i| (i, x)),
                None => hotbar::find_rod(&slot, ours()),
            };
            if let Some((i, x)) = found {
                let rod = self.rods[i].clone();
                self.named = true;
                self.status.lock().unwrap().unknown = None;
                if hotbar::holding_another(&frame, x) {
                    self.io.tap(Key::One);
                    self.wait(0.5)?;
                }
                self.hand = game.map_or(rod.name.clone(), |g| g.0.to_string());
                if rod.reel_style == ReelStyle::Dreambreaker {
                    // There's nothing to learn about it.
                    (self.relearn, self.poor) = (None, None);
                }
                let poor = self.poor.take().is_some_and(|p| p == rod.name);
                if poor || self.relearn.is_some() || rod.outdated() || rod.doubtful(wiki::known(&rod.name).and_then(|f| f.width())) {
                    return self.discover(self.hand.clone(), false);
                }
                self.become_rod(rod);
                return Ok(());
            }
            // A name from the game's own list needs less proof than any other text.
            if let Some((name, _)) = game {
                strange.extend([name.to_string(), name.to_string()]);
            } else {
                let near: Vec<Word> = words.iter().filter(|w| slot.iter().any(|s| s.x0 == w.x0 && s.y0 == w.y0) || hotbar::visible(std::slice::from_ref(*w))).cloned().collect();
                strange.extend(hotbar::unknown_rod(&frame, &near, ours()));
            }
            if strange.iter().filter(|s| Some(*s) == strange.last()).count() >= 3 {
                break;
            }
            self.wait(0.12)?;
        }
        self.named = false;
        // Only text that reads the same again and again is a name.
        let unknown = strange.iter().find(|s| strange.iter().filter(|t| t == s).count() >= 3).cloned();
        self.status.lock().unwrap().unknown = unknown.clone();
        if let Some(name) = unknown.filter(|n| self.relearn.is_some() || !self.ignored.contains(n)).or(self.relearn.clone()) {
            return self.discover(name, false);
        }
        Ok(())
    }

    fn cast(&mut self) -> Result<(), Halt> {
        self.io.aim(0.5, 0.4);
        self.wait(0.1)?;
        self.io.mouse(true);
        self.wait(self.profile.cast_hold)?;
        self.io.mouse(false);
        self.status.lock().unwrap().casts += 1;
        self.wait(self.profile.bobber_wait)
    }

    /// Fishes with a rod nobody knows yet until its bar and fish are clear, then stops
    /// so the person can say whether to keep what was made.
    fn discover(&mut self, name: String, open: bool) -> Result<(), Halt> {
        {
            let mut s = self.status.lock().unwrap();
            (s.learning, s.rod) = (Some(name.clone()), None);
        }
        self.facts(&name);
        let strike_key = self.profile.strike_key;
        self.profile = Profile { name: name.clone(), strike_key, ..Profile::default() };
        self.metronome = None;
        // After a pause it goes on with what it had.
        let mut study = self.study.take().filter(|s| s.name == name).unwrap_or_else(|| Study {
            name, seen: Recording::default(), best: None, casts: 0, why: "No fish took the bait.".into(), proof: vec![]
        });
        let end = self.experiment(&mut study, open);
        self.io.mouse(false);
        let result = match end {
            Ok(Some(result)) => result,
            Ok(None) => {
                self.study = Some(study);
                return Ok(());
            }
            Err(e) => {
                self.study = Some(study);
                return Err(e);
            }
        };
        let Study { name, mut seen, .. } = study;
        let facts = self.facts(&name);
        let result = result.map(|mut l| { l.notes.extend(facts.notes()); l });
        let pictures = std::mem::take(&mut seen.pictures);
        seen.name = Some(name.clone());
        if let (true, Some(to)) = (self.io.real_time(), crate::learn::keep_at()) {
            let _ = seen.save(&to);
        }
        let mut s = self.status.lock().unwrap();
        (s.made, s.learning, s.unknown) = (Some(std::sync::Arc::new(Made { name, result, pictures })), None, None);
        drop(s);
        self.stop.store(true, Ordering::Relaxed);
        Err(Halt::Stopped)
    }

    /// None if the rod may have been changed for another one.
    fn experiment(&mut self, study: &mut Study, mut open: bool) -> Result<Option<Result<Learned, String>>, Halt> {
        while study.casts < 6 {
            if self.bag_open() {
                self.wait_for_bag()?;
                return Ok(None);
            }
            study.casts += 1;
            if !std::mem::take(&mut open) {
                self.phase("New rod: casting");
                self.cast()?;
                match self.shake_blind(&mut study.seen)? {
                    None => return Ok(None),
                    Some(false) => continue,
                    Some(true) => {}
                }
            }
            let played = self.reel_blind(study)?;
            self.io.mouse(false);
            self.status.lock().unwrap().reels += 1;
            self.phase("New rod: working it out");
            let auto = self.auto.as_ref().expect("names are only read with Auto on");
            // The better it played, the less there is to learn from: the fish hardly left the middle
            // of the bar. But then what it played with was right.
            let proven = study.best.clone().filter(|p| played && p.reel_style == ReelStyle::Standard);
            match learn_as(&study.seen, auto, &study.name, wiki::known(&study.name).and_then(|f| f.width())) {
                // It has to have worked in the game too, unless the fish keep getting away.
                // And it has to agree with the pictures.
                Ok(l) if (played && l.sure >= 0.8 && self.check(study, &l.rod)) || (study.casts >= 4 && l.sure >= 0.7) => return Ok(Some(Ok(l))),
                _ if proven.as_ref().is_some_and(|p| self.check(study, p)) => {
                    let rod = Profile { name: study.name.clone(), ..proven.expect("just checked") };
                    return Ok(Some(Ok(Learned { rod, notes: vec![], sure: 0.9 })));
                }
                Ok(l) => study.best = Some(l.rod),
                Err(e) => study.why = e,
            }
            self.wait(self.profile.after_reel_wait)?;
        }
        Ok(Some(Err(std::mem::take(&mut study.why))))
    }

    /// Goes through the pictures of the reel with what was learned, and keeps them for the
    /// person with the bar and the fish marked. Whether they agree.
    fn check(&self, study: &Study, rod: &Profile) -> bool {
        if rod.reel_style != ReelStyle::Standard {
            return true;
        }
        let (mut right, mut all) = (0, 0);
        for (n, (_, f)) in study.proof.iter().enumerate() {
            let (d, ok) = agrees(f, album::PART, rod);
            if let Some(ok) = ok { (right, all) = (right + ok as u32, all + 1); }
            if self.io.real_time() {
                let mut f = f.clone();
                album::mark(&mut f, album::PART, rod.track, d);
                album::save(&study.name, format!("learning-{}", n + 1), f);
            }
        }
        all < 4 || right * 10 >= all * 6
    }

    /// Shakes without knowing what the reel looks like: the hotbar leaves when it opens.
    /// None if the bag was opened.
    fn shake_blind(&mut self, seen: &mut Recording) -> Result<Option<bool>, Halt> {
        self.phase("New rod: shaking");
        let end = self.io.now() + self.profile.shake_timeout;
        self.io.tap(Key::Nav);
        self.nav_on = true;
        let (mut look, mut gone) = (self.io.now(), 0);
        let off = |me: &mut Self| {
            me.io.tap(Key::Nav); // left on, it keeps the player from moving
            me.nav_on = false;
        };
        while self.io.now() < end {
            if let Err(e) = self.guard() {
                if matches!(e, Halt::Stopped) && self.io.focused() { off(self) }
                return Err(e);
            }
            if self.io.now() >= look {
                if self.hotbar_up() {
                    gone = 0;
                    look = self.io.now() + 0.25;
                    self.snap(seen, 0.0, false);
                } else {
                    gone += 1;
                    if gone >= 2 {
                        if self.bag_open() {
                            off(self);
                            self.wait_for_bag()?;
                            return Ok(None);
                        }
                        self.nav_on = false;
                        return Ok(Some(true));
                    }
                }
            }
            if gone == 0 {
                self.io.tap(Key::Enter);
            }
            self.io.sleep(self.profile.shake_interval);
        }
        off(self);
        Ok(Some(false))
    }

    /// Adds a picture of the reel, or of the place where it will be.
    fn snap(&mut self, seen: &mut Recording, held: f32, reeling: bool) -> Option<Frame> {
        let t = self.io.now();
        let band = self.io.grab(BAND)?;
        let checked = reeling && seen.shots.iter().rev().find(|s| s.checked).is_none_or(|s| t - s.t > 0.2);
        let look = self.auto.as_ref().filter(|_| checked).and_then(|a| {
            let view = a.view();
            a.identify(&self.io.grab(view)?, view)
        });
        if reeling && seen.pictures.len() < 10 && seen.shots.len() % 60 == 30 {
            seen.pictures.extend(self.io.grab([0.0, 0.6, 1.0, 1.0]));
        }
        let small = band.sized((1280.0 * (BAND[2] - BAND[0])) as usize);
        seen.shots.push(Shot { t, band: small, small: None, look, checked, held, reeling: Some(reeling) });
        if seen.shots.len() > 1100 {
            seen.shots.drain(..100);
        }
        Some(band)
    }

    /// Reels in with a bar it has to find first: it taps back and forth, sees what moves with
    /// that, and plays as soon as it knows. Returns whether it played well.
    fn reel_blind(&mut self, study: &mut Study) -> Result<bool, Halt> {
        self.phase("New rod: looking for its bar");
        let start = self.io.now();
        let (mut control, mut job): (Controller, Option<JoinHandle<Option<Profile>>>) = (Controller::default(), None);
        let (mut flips, mut proof_at) = (false, start + 1.0);
        study.proof.clear();
        // Which way the bar is being pushed: whether that's right, until when, and how the bar should be moving from that.
        let (mut down, mut until, mut speed, mut place) = (false, start, 0f32, 0f32);
        let (mut last, mut held, mut shot_at) = (start, 0f32, start);
        let (mut fresh, mut lost_at, mut look) = (0, start, start + 0.6);
        let (mut good, mut all, mut luck, mut shake) = (0u32, 0u32, 77u32, start);
        // Looks with the fish in the bar.
        let mut inside = 0u32;
        loop {
            self.guard()?;
            let now = self.io.now();
            let dt = now - last;
            last = now;
            if down { held += dt }
            speed += if down { dt } else { -dt } * 1.5;
            place = (place + speed * dt).clamp(-0.5, 0.5);
            if now - start > self.profile.reel_timeout {
                break;
            }
            let found = study.best.as_ref().map(|p| p.reel_style != ReelStyle::Standard);
            if found == Some(true) {
                // It plays like one of ours with a mechanic of its own, so that takes over.
                self.profile = study.best.clone().expect("just found");
                if auto::is_lullaby(&self.profile) {
                    self.metronome = Some(Metronome::new(self.profile.melody));
                    self.lullaby()?;
                } else {
                    self.reel()?;
                }
                return Ok(true);
            }
            let frame = if now - shot_at >= 0.036 {
                let share = held / (now - shot_at).max(0.001);
                (held, shot_at, fresh) = (0.0, now, fresh + 1);
                flips = wiki::known(&study.name).is_some_and(|f| f.flips);
                if now >= proof_at && study.proof.len() < 16 {
                    proof_at = now + 1.5;
                    study.proof.extend(self.io.grab(album::PART).map(|f| (now, f)));
                }
                self.snap(&mut study.seen, share.min(1.0), true)
            } else {
                self.io.grab(BAND)
            };
            let Some(frame) = frame else { self.io.sleep(0.02); continue };
            let d = study.best.as_ref().map(|p| detect(&frame, BAND, p)).unwrap_or_default();
            {
                let mut s = self.status.lock().unwrap();
                s.strip = frame.crop(BAND, study.best.as_ref().map_or(self.profile.track, |p| p.track)).unwrap_or_default();
                s.detection = d;
            }
            let now = self.io.now();
            if d.complete() {
                lost_at = now;
                good += 1;
                inside += d.bar.zip(d.fish).is_some_and(|(b, q)| q > b.0 && q < b.1) as u32;
            }
            all += study.best.is_some() as u32;
            control.flips = flips;
            let hold = if let (Some(p), true) = (&study.best, now - lost_at < 0.3) {
                control.update(now, d, None, p) ^ control.flipped
            } else {
                // Taps of uneven length, with the bar kept about in the middle.
                if now >= until {
                    down = !down;
                    luck = luck.wrapping_mul(1664525).wrapping_add(1013904223);
                    let drift = (speed * 0.3 + place * 0.25) * if down { -1.0 } else { 1.0 };
                    until = now + (0.13 + (luck >> 20) as f32 / 4096.0 * 0.2 + drift).clamp(0.06, 0.45);
                }
                // In case the hotbar left before the reel opened.
                if study.best.is_none() && now >= shake && now - start < 15.0 {
                    shake = now + 0.3;
                    self.io.tap(Key::Enter);
                }
                if now >= look {
                    look = now + 0.5;
                    if self.hotbar_up() {
                        break; // the reel is over
                    }
                }
                down
            };
            if hold != down {
                (down, until) = (hold, now);
            }
            self.guard()?;
            self.io.mouse(hold ^ control.flipped);
            if job.as_ref().is_some_and(|j| j.is_finished() || !self.io.real_time()) {
                if let Some(p) = job.take().and_then(|j| j.join().ok()).flatten() {
                    self.phase("New rod: playing it");
                    (study.best, lost_at, control, good, all) = (Some(p), now, control.again(), 0, 0);
                    inside = 0;
                }
            } else if let (None, Some(auto), true) = (&job, &self.auto, fresh >= if study.best.is_some() { 30 } else { 45 } && (study.best.is_none() || now - lost_at > 0.3)) {
                // Only the latest part, so it's quick.
                fresh = 15;
                let calm = study.seen.shots.iter().filter(|s| s.reeling == Some(false)).rev().take(30);
                let mut shots: Vec<Shot> = study.seen.shots.iter().filter(|s| s.reeling == Some(true)).rev().take(200).chain(calm).cloned().collect();
                shots.sort_by(|a, b| a.t.total_cmp(&b.t));
                let (part, auto) = (Recording { shots, ..Recording::default() }, Auto { rods: auto.rods.clone() });
                let name = study.name.clone();
                job = Some(std::thread::spawn(move || learn_as(&part, &auto, &name, wiki::known(&name).and_then(|f| f.width())).ok().map(|l| l.rod)));
            }
            self.io.sleep(if study.best.is_some() { 0.004 } else { 0.01 });
        }
        // The last pictures may have been taken after the reel closed.
        let end = self.io.now() - 1.0;
        study.seen.shots.retain(|s| s.t < end || s.reeling == Some(false));
        study.proof.retain(|p| p.0 < end);
        Ok(good > 80 && good * 100 >= all * 75 && inside * 100 >= good * 60)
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
            ReelStyle::Dreambreaker => return Reader::VIEW,
        };
        let watched = p.extras.iter().map(|e| e.watch);
        let facts = wiki::known(&p.name).filter(|_| p.reel_style == ReelStyle::Standard).unwrap_or_default();
        let above = (facts.catch || facts.dodge).then_some([p.track[0], Things::TOP, p.track[2], p.track[3]]).or(facts.charge.map(|_| [p.track[0], METER.0, p.track[2], p.track[3]]));
        let extra = extra.or(above);
        [p.bar_track, p.fish_track, p.fish_alt, p.bar_also.as_ref().map(|b| b.0), extra].into_iter().flatten().chain(watched).fold(p.track, |a, b| {
            [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
        })
    }

    fn look(&mut self) -> (Frame, Detection) {
        let view = self.view();
        let Some(frame) = self.io.grab(view) else { return Default::default() };
        let detection = if self.profile.reel_style == ReelStyle::Lullaby {
            Detection::default()
        } else if self.profile.reel_style == ReelStyle::Dreambreaker {
            self.profile.track = Reader::track(&frame, view);
            self.dream.read(&frame, view).map(|s| s.detection()).unwrap_or_default()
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
            Some(m) => m.active(&frame, self.view()) || (self.auto.is_some() && detect(&frame, self.view(), &self.profile).complete()),
            None => d.complete(),
        }
    }

    /// True once the reel is on screen.
    fn shake(&mut self) -> Result<bool, Halt> {
        let r = self.shake_until_bite();
        match r {
            // Left on, UI navigation keeps the player from moving.
            Err(Halt::Stopped) if self.nav_on && self.io.focused() => {
                self.io.tap(Key::Nav);
                self.nav_on = false;
            }
            Err(_) => {}
            Ok(_) => self.nav_on = false,
        }
        r
    }

    fn shake_until_bite(&mut self) -> Result<bool, Halt> {
        self.phase("Shaking");
        let end = self.io.now() + self.profile.shake_timeout;
        if self.profile.shake_mode == ShakeMode::Navigation {
            self.io.tap(Key::Nav);
            self.nav_on = true;
        }
        self.sighting = (None, 0);
        let (mut look_for_bag, mut unseen) = (self.io.now() + 0.5, 0);
        while self.io.now() < end {
            self.guard()?;
            let (open, sure) = self.spot();
            if sure {
                // A person's own rod can be set up wrong and see a bar in the scenery.
                if self.profile.trusted || !self.hotbar_up() {
                    return Ok(true);
                }
                self.sighting = (None, 0);
                self.io.tap(Key::Enter);
                self.wait(self.profile.shake_interval)?;
                continue;
            }
            if !open && self.io.now() >= look_for_bag {
                let bag = self.bag_open();
                // No hotbar and no bag: the reel is open, and this rod's macro doesn't see it.
                let able = self.auto.is_some() && self.named && self.profile.reel_style == ReelStyle::Standard;
                unseen = if able && !bag && !self.hotbar_up() && !self.reel_open() { unseen + 1 } else { 0 };
                if unseen >= 3 {
                    self.nav_on = false;
                    return self.discover(self.hand.clone(), true).map(|_| false);
                }
                if bag {
                    if self.profile.shake_mode == ShakeMode::Navigation {
                        self.io.tap(Key::Nav); // leave it off, as it was before this cast
                        self.nav_on = false;
                    }
                    self.wait_for_bag()?;
                    return Ok(false);
                }
                look_for_bag = self.io.now() + if unseen > 0 { 0.25 } else { 1.0 };
            }
            // Stop pressing as soon as the reel might be open.
            if !open {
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

    fn dreambreaker(&mut self) -> Result<(), Halt> {
        let (mut steer, view, start) = (Steer::default(), Reader::VIEW, self.io.now());
        steer.old = self.dream_old;
        let (mut seen, mut shot_at, mut shots) = (start, start + 1.0, vec![]);
        while self.io.now() - seen < 0.7 {
            self.guard()?;
            if self.io.now() - start > self.profile.reel_timeout {
                self.status.lock().unwrap().timeouts += 1;
                return Ok(());
            }
            let Some(frame) = self.io.grab(view) else { self.io.sleep(0.01); continue };
            let (now, got) = (self.io.now(), self.dream.read(&frame, view));
            self.profile.track = Reader::track(&frame, view);
            {
                let mut s = self.status.lock().unwrap();
                s.strip = frame.crop(view, self.profile.track).unwrap_or_default();
                s.detection = got.map(|g| g.detection()).unwrap_or_default();
                s.ticks = steer.progress().map(|p| ((p * 100.0) as u8, 100));
            }
            if let Some(g) = got {
                seen = now;
                let hold = steer.update(now, &g);
                // Focus can change during the capture; never click another window.
                self.guard()?;
                self.io.mouse(hold);
                if self.io.real_time() && self.auto.is_some() && now >= shot_at && shots.len() < 12 {
                    shot_at = now + 1.0;
                    let about = format!("{:.0}-percent-{}", steer.progress().unwrap_or(0.0) * 100.0, if steer.turned { "turned" } else { "normal" });
                    shots.extend(self.io.grab(album::PART).map(|f| (f, g, about)));
                }
            }
            self.io.sleep(0.004);
        }
        self.io.mouse(false);
        self.dream_old = steer.old;
        for (n, (mut f, g, about)) in shots.into_iter().enumerate() {
            album::mark(&mut f, album::PART, self.profile.track, g.detection());
            album::save(&self.profile.name, format!("last-{:02}-{about}", n + 1), f);
        }
        self.status.lock().unwrap().reels += 1;
        Ok(())
    }

    fn reel(&mut self) -> Result<(), Halt> {
        self.phase("Reeling");
        if self.profile.reel_style == ReelStyle::Dreambreaker {
            return self.dreambreaker();
        }
        let mut control = Controller::default();
        let style = self.profile.reel_style;
        let mut strike = (style == ReelStyle::BlackFairy).then(|| Strike::new(self.profile.strike_key));
        let mut slashes = (style == ReelStyle::Fabulous).then(Slashes::default);
        let mut zodiac = (style == ReelStyle::Stellarwave).then(Zodiac::new);
        let mut notes = (style == ReelStyle::Pinion).then(Notes::default);
        let mut zones = (style == ReelStyle::Noiseform).then(Zones::default);
        let facts = if style == ReelStyle::Standard { self.facts(&self.profile.name.clone()) } else { Facts::default() };
        control.flips = facts.flips;
        let (mut things, mut charge, mut down) = ((facts.catch || facts.dodge).then(Things::default), Charge::default(), false);
        let mut click_at = None;
        let mut watch = Watch::default();
        let mut tries = 0;
        let view = self.view();
        let start = self.io.now();
        let (mut bar_seen, mut any_seen, mut both_seen) = (start, start, start);
        let (mut looks, mut whole, mut shots, mut shot_at) = (0u32, 0u32, vec![], start + 1.0);
        let keep = self.io.real_time() && self.auto.is_some();
        loop {
            self.guard()?;
            let (frame, mut d) = self.look();
            let now = self.io.now();
            if d.bar.is_some() {
                bar_seen = now;
            }
            if d.bar.is_some() || d.fish.is_some() {
                any_seen = now;
            }
            if d.complete() {
                both_seen = now;
            }
            if now - start > 1.0 {
                (looks, whole) = (looks + 1, whole + d.complete() as u32);
            }
            if keep && now >= shot_at && shots.len() < 8 {
                shot_at = now + 2.0;
                shots.extend(self.io.grab(album::PART).map(|f| (f, d)));
            }
            if now - any_seen > 0.7 || now - bar_seen > 1.5 {
                break;
            }
            // Scenery can look like half a reel. The hotbar being back says it's over.
            if !self.profile.trusted && now - both_seen > 0.4 {
                both_seen = now;
                if self.hotbar_up() {
                    break;
                }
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
            let (acts, lead) = watch.update(now, &frame, view, &self.profile);
            if let Some(t) = &mut things {
                let there = t.update(now, &frame, view, &self.profile, d);
                d = t.whole(d);
                goal = goal.or(if facts.dodge { avoid(&there, d) } else { there.first().map(|t| Goal { at: (t.0 + t.1) / 2.0, slack: 0.6, firm: false }) });
            }
            let mut hold = control.update(now, d, goal.or(lead), &self.profile);
            if let Some(need) = facts.charge {
                let full = charge.update(now, meter(&frame, view, self.profile.track, d), down, need);
                if let Some(h) = full.and_then(|c| control.swing(now, d, c, (need + 0.04).min(0.95), &self.profile)) {
                    hold = h;
                }
                self.status.lock().unwrap().strikes = charge.hits;
            }
            down = hold;
            // Focus can change during the capture; never click another window.
            self.guard()?;
            self.io.mouse(hold);
            if strike.as_mut().is_some_and(|s| s.update(now, &frame, view)) {
                self.io.tap(Key::Strike(self.profile.strike_key));
                self.status.lock().unwrap().strikes += 1;
            }
            for (act, x, y) in acts {
                self.guard()?;
                match act {
                    Act::Press(k) => if let Some(k) = named_key(&k) { self.io.tap(k) },
                    Act::Click => {
                        self.io.aim(x, y);
                        for down in [false, true, false] {
                            self.guard()?;
                            self.io.mouse(down);
                            self.io.sleep(0.034);
                        }
                        self.io.aim(0.5, 0.4);
                    }
                    Act::BarTo => {}
                }
                self.status.lock().unwrap().clicks += 1;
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
                    let (x, y) = z.click_at(&frame, view, k);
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
        let name = self.profile.name.clone();
        let poor = looks > 60 && whole * 2 < looks;
        // Once is enough: what this version learned is as good as it gets by itself.
        if poor && self.named && self.auto.is_some() && style == ReelStyle::Standard && self.profile.made < 3 {
            self.poor = Some(name.clone());
        }
        let stuck = zodiac.is_some_and(|z| z.lit == 0);
        if keep && (poor || stuck || !self.shown.contains(&name)) {
            for (n, (mut f, d)) in shots.into_iter().enumerate() {
                album::mark(&mut f, album::PART, self.profile.track, d);
                album::save(&name, format!("{}-{}", if poor || stuck { "trouble" } else { "reel" }, n + 1), f);
            }
            self.shown.push(name);
        }
        Ok(())
    }

    fn lullaby(&mut self) -> Result<(), Halt> {
        self.phase("Playing melody");
        let (start, view) = (self.io.now(), self.view());
        let mut seen = start;
        let mut arc = self.auto.is_some().then(Arc::default);
        while self.io.now() - seen < 0.2 {
            self.guard()?;
            if self.io.now() - start > self.profile.reel_timeout {
                self.status.lock().unwrap().timeouts += 1;
                return Ok(());
            }
            let (frame, _) = self.look();
            let now = self.io.now();
            let bar = self.auto.is_some() && detect(&frame, view, &self.profile).bar.is_some();
            let m = self.metronome.as_mut().expect("set for this reel style");
            if bar || m.active(&frame, view) {
                seen = now;
                let clicks = match &mut arc {
                    Some(a) => a.update(now, &frame, view),
                    None => m.update(&frame, view),
                };
                for _ in 0..clicks {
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
        if self.hotbar_up() || !self.already_open()? {
            if std::mem::take(&mut self.nav_on) {
                self.io.tap(Key::Nav); // still on from before the pause
            }
            if self.bag_open() {
                self.wait_for_bag()?;
            }
            self.read_rod()?;
            self.phase("Casting");
            self.cast()?;
            if !self.shake()? {
                let mut s = self.status.lock().unwrap();
                s.timeouts += 1;
                // Its reel may have been open all along. Casting again would click over it.
                if s.unknown.is_some() && !self.named {
                    self.stop.store(true, Ordering::Relaxed);
                }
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
