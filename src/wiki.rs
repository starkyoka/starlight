//! What the Fisch wiki says about a rod: how wide its bar is and what else it does.
//! Only the rod's name is sent, and everything still works without internet.
use std::{collections::HashMap, sync::Mutex};

/// What matters for playing a rod.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    /// The bar is 30% of the track plus this.
    pub control: Option<f32>,
    /// The controls turn around in the middle of the reel.
    pub flips: bool,
    /// Holding fills a meter, and letting go when it's this full is worth progress.
    pub charge: Option<f32>,
    /// Every press and release is worth progress.
    pub mash: bool,
    /// Things fall on the bar that are good to catch, or bad to touch.
    pub catch: bool,
    pub dodge: bool,
    /// The bar gets wider or narrower while reeling.
    pub resizes: bool,
    /// Needs something Starlight can't do by itself.
    pub beyond: Option<&'static str>,
}

impl Facts {
    /// How wide the bar is, as a share of the track.
    pub fn width(&self) -> Option<f32> {
        self.control.filter(|_| !self.resizes).map(|c| (0.3 + c).clamp(0.05, 1.0))
    }

    /// In words, the most important first.
    pub fn notes(&self) -> Vec<String> {
        let mut out = vec![];
        if let Some(b) = self.beyond { out.push(b.to_string()); }
        if self.flips { out.push("Its controls turn around, and I turn around with them.".into()); }
        if let Some(c) = self.charge { out.push(format!("I hold to charge it and let go at {:.0}%.", c * 100.0)); }
        if self.dodge { out.push("I keep the bar away from what would hit it.".into()); }
        if self.catch { out.push("I catch what falls on the bar.".into()); }
        if self.mash { out.push("Every tap counts, and steering it takes plenty of them.".into()); }
        if self.resizes { out.push("Its bar changes size, and I follow that.".into()); }
        out
    }

    /// From the source text of a rod's page.
    pub fn read(page: &str) -> Facts {
        let field = |name: &str| page.lines().find_map(|l| {
            let (key, value) = l.trim().strip_prefix('|')?.split_once('=')?;
            (key.trim() == name).then(|| value.trim().to_string())
        });
        let low = page.to_lowercase();
        let ability = low.find("{{ability").map(|i| &low[i..]).unwrap_or("");
        let ability = ability.find("\n}}").map_or(ability, |i| &ability[..i]);
        // Links, bold text and templates around words.
        let plain: String = ability.replace("'''", "").replace(['[', ']', '{', '}'], " ");
        let has = |w: &str| plain.contains(w);
        let line = |all: &[&str]| plain.lines().any(|l| all.iter().all(|w| l.contains(w)));
        // A change of Control during the reel: "Reduces Control by", "-0.15 Control", "Control is gradually".
        let control = plain.lines().filter(|l| l.starts_with("|mechanic")).any(|l| l.match_indices("control").any(|(i, w)| {
            let (before, after) = (l[..i].trim_end_matches(['\'', ' ']), &l[i + w.len()..]);
            !after.starts_with(" bar") && (after.starts_with(" is gradually") || ["reduces", "sets", "base", "times;", "%"].iter().any(|e| before.ends_with(e)) || before.ends_with(|c: char| c.is_ascii_digit()))
        }));
        let charge = plain.lines().find(|l| l.contains("released") && l.contains("charge") && l.contains('%')).and_then(|l| {
            let before = &l[..l.find('%')?];
            let digits: String = before.chars().rev().take_while(char::is_ascii_digit).collect::<Vec<_>>().into_iter().rev().collect();
            digits.parse::<f32>().ok().map(|v| v / 100.0).filter(|v| (0.3..1.0).contains(v))
        });
        Facts {
            control: field("control").and_then(|v| v.parse().ok()),
            flips: line(&["input", "invert"]) || line(&["control", "invert"]) || line(&["control", "reversed"]),
            charge,
            mash: has("every start and end of an input"),
            catch: line(&["falling", "bar"]) || line(&["fall", "landing on the control bar"]) || line(&["lands on the control bar"]) || line(&["drops fruit"])
                || line(&["collected when the control bar"]) || line(&["fall every", "grabbing"]) || line(&["landing on the bar", "grants"]),
            dodge: has("dodg") || line(&["hits the player's control bar"]),
            resizes: control || line(&["bar", "decreases in size"]) || line(&["bar", "expands in size"]) || line(&["control every 0."]) || line(&["control gradually"]) || line(&["control slowly"]) || line(&["squeezed"]),
            beyond: if has("rhythm game") { Some("It's a rhythm game with lanes, which I can't play yet.") }
                else if line(&["dark fish", "white"]) || has("two fish") || has("two simultaneous") { Some("It has two fish, and I can only follow one.") }
                else if has("special action keybind") { Some("It needs a key at the right moment. Use \"I'll fish\" to show me.") }
                else { None },
        }
    }
}

/// Rods whose mechanics matter, for when there's no internet: name, control and what they do.
const KNOWN: &str = "Dreambreaker 0.23 flips|Maelstrom 0.15 charge80|Cupid's Bow -0.02 charge80|Requiem 0.1 mash|MiguRod 0.101 dodge|Meteoric Rod 0.05 dodge|Santa's Miracle Rod 0.25 catch|Fallen Divinity 0.11 catch|Fruitline 0 catch|Lemonade Serenade 0.2 catch resizes|Santa's Wishkeeper 0.2 catch resizes|Turkey-Leg Line 0.126 catch|Nates Blade 0 resizes|Luminescent Oath 0.1 resizes|Ruinous Oath 0.08 resizes|Verdant Oath 0.1 resizes|Castbound 0.14 resizes|Merlin's Staff 0.1 resizes|Chasm-Stalker 0.3 resizes|Polaris Serenade 0.4|Onirifalx 0.17|Blade Of Glorp 0.05|Apollo's Sunshot 0.1|Halibut Harpoon 0.1|Cheeto Rod -0.1|Nevermoor 0.12|Thalassar's Ruin -0.2|Tranquility Rod 0.15 lanes|Remembrance -0.1 two|D.R.E.D. 0.22 two|Record Breaker 0.22 key|Oppressor 0.1 key";

static SEEN: Mutex<Option<HashMap<String, Facts>>> = Mutex::new(None);

/// Names that were asked about since the program started. "" is the list of all rods.
static ASKED: Mutex<Vec<String>> = Mutex::new(vec![]);

fn first_time(name: &str) -> bool {
    let mut asked = ASKED.lock().unwrap();
    let new = !asked.iter().any(|a| a == name);
    if new { asked.push(name.into()); }
    new
}

/// Asks the wiki about a rod in the background. `known` has the answer when it's there.
pub fn look_up(name: &str) {
    let name = crate::hotbar::known_name(name).unwrap_or(name).to_string();
    if name.len() > 2 && first_time(&name) {
        std::thread::spawn(move || if let Some(text) = page(&name) { remember(&name, &text); });
    }
}

/// Learns the names of rods that are newer than this program, in the background.
pub fn refresh_names() {
    if first_time("") {
        std::thread::spawn(|| if let Some(all) = rods() { crate::hotbar::add_names(&all); });
    }
}

/// What's known about a rod right now.
pub fn known(name: &str) -> Option<Facts> {
    let name = crate::hotbar::known_name(name).unwrap_or(name);
    if let Some(f) = SEEN.lock().unwrap().as_ref().and_then(|s| s.get(name).cloned()) {
        return Some(f);
    }
    built_in(name)
}

fn built_in(name: &str) -> Option<Facts> {
    KNOWN.split('|').find_map(|l| {
        let rest = l.strip_prefix(name)?.strip_prefix(' ')?;
        let mut words = rest.split(' ');
        let mut f = Facts { control: words.next()?.parse().ok(), ..Facts::default() };
        f.control?;
        for w in words {
            match w {
                "flips" => f.flips = true,
                "charge80" => f.charge = Some(0.8),
                "mash" => f.mash = true,
                "dodge" => f.dodge = true,
                "catch" => f.catch = true,
                "resizes" => f.resizes = true,
                "lanes" => f.beyond = Some("It's a rhythm game with lanes, which I can't play yet."),
                "two" => f.beyond = Some("It has two fish, and I can only follow one."),
                _ => f.beyond = Some("It needs a key at the right moment. Use \"I'll fish\" to show me."),
            }
        }
        Some(f)
    })
}

/// Remembers a rod's page.
pub fn remember(name: &str, page: &str) -> Facts {
    let mut f = Facts::read(page);
    // The page can put something in words that aren't understood.
    if let Some(k) = built_in(name) {
        f = Facts { control: f.control.or(k.control), flips: f.flips || k.flips, charge: f.charge.or(k.charge), mash: f.mash || k.mash, catch: f.catch || k.catch,
            dodge: f.dodge || k.dodge, resizes: f.resizes || k.resizes, beyond: f.beyond.or(k.beyond) };
    }
    SEEN.lock().unwrap().get_or_insert_default().insert(name.into(), f.clone());
    f
}

/// Letters that can't be in a web address are written as numbers.
fn escape(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

const API: &str = "https://fischipedia.org/w/api.php?format=json&action=query&";

#[cfg(windows)]
fn get(url: &str) -> Option<serde_json::Value> {
    use windows::{core::HSTRING, Foundation::Uri, Web::Http::HttpClient};
    let client = HttpClient::new().ok()?;
    client.DefaultRequestHeaders().ok()?.UserAgent().ok()?.TryParseAdd(&HSTRING::from("Starlight/0.3")).ok()?;
    let text = client.GetStringAsync(&Uri::CreateUri(&HSTRING::from(url)).ok()?).ok()?.get().ok()?;
    serde_json::from_str(&text.to_string()).ok()
}

#[cfg(not(windows))]
fn get(_: &str) -> Option<serde_json::Value> {
    None
}

/// The source text of a rod's page. Waits for the internet.
pub fn page(name: &str) -> Option<String> {
    let v = get(&format!("{API}redirects=1&prop=revisions&rvprop=content&rvslots=main&titles={}", escape(name)))?;
    let page = v["query"]["pages"].as_object()?.values().next()?;
    page["revisions"][0]["slots"]["main"]["*"].as_str().map(String::from)
}

/// Every rod the wiki has a page for. Waits for the internet.
pub fn rods() -> Option<Vec<String>> {
    let (mut out, mut from) = (vec![], String::new());
    for _ in 0..4 {
        let v = get(&format!("{API}list=categorymembers&cmlimit=500&cmnamespace=0&cmtitle=Category%3AFishing%20Rods{from}"))?;
        out.extend(v["query"]["categorymembers"].as_array()?.iter().filter_map(|m| m["title"].as_str()).filter(|t| t.len() > 4 && !t.contains(':')).map(String::from));
        match v["continue"]["cmcontinue"].as_str() {
            Some(c) => from = format!("&cmcontinue={}", escape(c)),
            None => break,
        }
    }
    Some(out)
}
