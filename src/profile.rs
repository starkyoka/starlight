//! Everything that differs between rods. Missing JSON fields use the defaults below.
use crate::rell::{Activity, TakeOut};
use serde::{Deserialize, Serialize};
use std::{fs, io, path::PathBuf};

/// Fractions of the Roblox client area: left, top, right, bottom.
pub type Region = [f32; 4];
pub type Rgb = [u8; 3];

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum ShakeMode {
    /// UI navigation key, then Enter repeatedly.
    Navigation,
    /// Finds the white shake button and clicks it.
    Click,
    /// Does nothing until the reel appears.
    Wait,
}

/// Which reel logic to run. Rods with a special minigame get their own.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum ReelStyle {
    Standard,
    /// Standard, plus a key press when the blade marker reaches the centre.
    BlackFairy,
    /// Standard, and counts slashes so the launcher can show the next pop.
    Fabulous,
    /// Standard, plus a click on each zodiac sign in order.
    Stellarwave,
    /// Standard, and moves the bar under falling music notes.
    Pinion,
    /// Standard, and moves the bar to the zone that was announced.
    Noiseform,
    /// Clicks lit metronome sections and leaves the bar alone.
    Lullaby,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum BarMode {
    /// `bar_colors` cover the body of the bar.
    Fill,
    /// `bar_colors` are the left edge and the right edge, for see-through bars.
    Edges,
    /// A dark box with thin bright sides. `bar_also` is a second strip to look
    /// for the sides in, for when something covers the first.
    Box,
}

/// The choices in Fisch's Special Action Keybind setting, minus the Mac one.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum StrikeKey {
    Shift,
    Ctrl,
    Alt,
    Space,
    F,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub name: String,
    pub accent: Rgb,
    pub reel_style: ReelStyle,
    pub track: Region,
    /// Set when the bar or fish is easier to see in a thinner strip.
    pub bar_track: Option<Region>,
    pub fish_track: Option<Region>,
    /// Where else the fish marker shows when effects cover it on the bar.
    pub fish_alt: Option<Region>,
    pub bar_mode: BarMode,
    pub bar_colors: Vec<Rgb>,
    pub bar_tolerance: u8,
    /// Share of rows that must match for a column to count.
    pub bar_rows: f32,
    /// Fraction of the track. Narrower matches are scenery.
    pub bar_min_width: f32,
    /// Gaps up to this fraction of the track don't split the bar.
    pub bar_gap: f32,
    /// A second strip that must match too, when scenery looks like the bar.
    pub bar_also: Option<(Region, Vec<Rgb>)>,
    /// Colors and least width of a plainer bar, used while the real one is hidden.
    pub bar_alt: Option<(Vec<Rgb>, f32)>,
    pub fish_colors: Vec<Rgb>,
    pub fish_tolerance: u8,
    pub fish_rows: f32,
    /// Fraction of the track. Wider matches are scenery.
    pub fish_max_width: f32,
    /// Extra braking in seconds, covering screen and input delay.
    pub lookahead: f32,
    /// Error (fraction of track) under which the mouse just taps.
    pub deadband: f32,
    pub cast_hold: f32,
    pub bobber_wait: f32,
    pub shake_mode: ShakeMode,
    pub shake_interval: f32,
    pub shake_timeout: f32,
    pub reel_timeout: f32,
    pub after_reel_wait: f32,
    pub strike_key: StrikeKey,
    /// Lullaby melody, 0 to 5.
    pub melody: usize,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            name: "New rod".into(),
            accent: [160, 170, 255],
            reel_style: ReelStyle::Standard,
            track: [0.3016, 0.8424, 0.6985, 0.8687],
            bar_track: None,
            fish_track: None,
            fish_alt: None,
            bar_mode: BarMode::Fill,
            bar_colors: vec![[255, 255, 255]],
            bar_tolerance: 16,
            bar_rows: 0.4,
            bar_min_width: 0.03,
            bar_gap: 0.0525,
            bar_also: None,
            bar_alt: None,
            fish_colors: vec![[67, 75, 91]],
            fish_tolerance: 8,
            fish_rows: 0.5,
            fish_max_width: 0.05,
            lookahead: 0.18,
            deadband: 0.01,
            cast_hold: 0.5,
            bobber_wait: 1.0,
            shake_mode: ShakeMode::Navigation,
            shake_interval: 0.05,
            shake_timeout: 25.0,
            reel_timeout: 120.0,
            after_reel_wait: 1.5,
            strike_key: StrikeKey::Shift,
            melody: 0,
        }
    }
}

/// Launcher choices that apply on top of any rod.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub rod: String,
    pub strike_key: StrikeKey,
    pub melody: usize,
    /// The rod list from top to bottom: built-in names and custom file names.
    pub order: Vec<String>,
    /// The last RELL Seas macro, and how it takes food off the heat.
    pub activity: Activity,
    pub take_out: TakeOut,
}

impl Default for Settings {
    fn default() -> Self {
        Self { rod: String::new(), strike_key: StrikeKey::Shift, melody: 0, order: vec![], activity: Activity::Fishing, take_out: TakeOut::Click }
    }
}

impl Settings {
    fn path() -> PathBuf {
        custom_dir().with_file_name("starlight-settings.json")
    }
    pub fn load() -> Self {
        fs::read_to_string(Self::path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }
    pub fn save(&self) -> io::Result<()> {
        fs::write(Self::path(), serde_json::to_string_pretty(self)?)
    }
}

pub fn builtin() -> Vec<Profile> {
    serde_json::from_str(include_str!("../rods-builtin/rods.json")).expect("built-in rods are valid JSON")
}

/// `rods` folder beside the exe, so the app stays portable.
pub fn custom_dir() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_default();
    exe.parent().map(|p| p.join("rods")).unwrap_or_else(|| "rods".into())
}

pub struct Custom {
    pub path: Option<PathBuf>,
    pub profile: Profile,
}

/// Returns the rods plus a message for each file that could not be read.
pub fn load_custom() -> (Vec<Custom>, Vec<String>) {
    let (mut rods, mut errors) = (vec![], vec![]);
    let Ok(dir) = fs::read_dir(custom_dir()) else { return (rods, errors) };
    for path in dir.flatten().map(|e| e.path()) {
        if path.extension().is_none_or(|e| e != "json") {
            continue;
        }
        let parsed = fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|s| serde_json::from_str(&s).map_err(|e| e.to_string()));
        match parsed {
            Ok(profile) => rods.push(Custom { path: Some(path), profile }),
            Err(e) => errors.push(format!("{}: {e}", path.display())),
        }
    }
    rods.sort_by_key(|r| r.profile.name.to_lowercase());
    (rods, errors)
}

pub fn save_custom(rod: &mut Custom) -> io::Result<()> {
    let dir = custom_dir();
    fs::create_dir_all(&dir)?;
    let path = rod.path.clone().unwrap_or_else(|| {
        let slug: String = rod.profile.name.chars()
            .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
            .collect();
        // The prefix also avoids reserved Windows names such as CON.
        (1..).map(|n| dir.join(format!("rod-{slug}-{n}.json"))).find(|p| !p.exists()).unwrap()
    });
    fs::write(&path, serde_json::to_string_pretty(&rod.profile)?)?;
    rod.path = Some(path);
    Ok(())
}
