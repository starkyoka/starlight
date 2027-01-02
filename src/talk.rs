//! The rod designer's conversation. Starlight asks the questions and keeps the
//! answers. A chatbot only picks words out of longer messages, and nothing it
//! says counts unless the person really wrote it.
use crate::{designer::{key_name, Draft, Feature}, profile::Rgb};
use serde::Deserialize;

/// What the chatbot found in one message, in the person's own words.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Facts {
    pub name: String,
    pub bar_color: String,
    pub things: Vec<Thing>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Thing {
    pub what: String,
    pub color: String,
    #[serde(rename = "where")]
    pub place: String,
    pub key: String,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Ask {
    Open,
    Name,
    Special,
    What,
    Color,
    Place,
    Act,
    Key,
    Bar,
    More,
    Done,
}

/// How a question can be answered besides writing.
pub enum Input {
    Text,
    Color,
    Choice(Vec<&'static str>),
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Part {
    what: String,
    color: Option<Rgb>,
    place: Option<&'static str>,
    act: Option<&'static str>,
    key: Option<String>,
}

pub struct Talk {
    ask: Ask,
    name: String,
    bar: Option<Vec<Rgb>>,
    parts: Vec<Part>,
    /// Nothing more to add.
    closed: bool,
    /// Made from a rod that already has a bar.
    copy: bool,
}

const COLORS: [(&str, Rgb); 28] = [
    ("red", [230, 40, 40]), ("crimson", [190, 20, 50]), ("orange", [255, 145, 35]), ("yellow", [255, 225, 40]), ("gold", [240, 190, 50]),
    ("golden", [240, 190, 50]), ("green", [60, 200, 80]), ("lime", [160, 240, 50]), ("teal", [30, 150, 150]), ("cyan", [60, 225, 240]),
    ("aqua", [60, 225, 240]), ("turquoise", [60, 215, 200]), ("blue", [50, 110, 235]), ("navy", [20, 30, 110]), ("purple", [150, 60, 225]),
    ("violet", [150, 90, 240]), ("lavender", [190, 160, 250]), ("pink", [255, 130, 190]), ("magenta", [235, 50, 200]), ("brown", [130, 80, 40]),
    ("black", [15, 15, 18]), ("gray", [130, 130, 135]), ("grey", [130, 130, 135]), ("silver", [195, 200, 205]), ("white", [255, 255, 255]),
    ("beige", [225, 205, 170]), ("peach", [255, 195, 160]), ("maroon", [110, 15, 30]),
];

fn words(s: &str) -> Vec<String> {
    s.to_lowercase().replace(['\'', '’'], "").split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect()
}

/// Every color named, in order, except ones the person says it is not.
pub fn colors(s: &str) -> Vec<Rgb> {
    let w = words(s);
    let mut out: Vec<Rgb> = vec![];
    for (i, t) in w.iter().enumerate() {
        let plain = t.strip_suffix("ish").unwrap_or(t);
        let Some((_, c)) = COLORS.iter().find(|c| c.0 == plain || c.0 == t || (plain == "redd" && c.0 == "red")) else { continue };
        let before = &w[i.saturating_sub(3)..i];
        if before.iter().any(|b| ["not", "isnt", "aint", "never"].contains(&b.as_str())) {
            continue;
        }
        let near = before.last().map_or("", String::as_str);
        let c = match near {
            "dark" | "deep" => c.map(|v| (v as u16 * 11 / 20) as u8),
            "light" | "pale" | "bright" | "baby" => c.map(|v| v + (255 - v) / 2),
            _ => *c,
        };
        if !out.contains(&c) {
            out.push(c);
        }
    }
    if let Some(h) = s.trim().strip_prefix('#').filter(|h| h.len() == 6) {
        if let Ok(v) = u32::from_str_radix(h, 16) {
            out.push([(v >> 16) as u8, (v >> 8) as u8, v as u8]);
        }
    }
    out
}

/// Colors of a bar: one, or a gradient through several.
fn bar_colors(s: &str) -> Option<Vec<Rgb>> {
    let mut c = colors(s);
    if c.is_empty() && words(s).iter().any(|w| w == "rainbow") {
        c = ["red", "yellow", "green", "blue", "purple"].iter().flat_map(|n| colors(n)).collect();
    }
    match c.len() {
        0 => None,
        1 => Some(c),
        n => Some((0..12).map(|i| {
            let at = i as f32 / 11.0 * (n - 1) as f32;
            let (a, b) = (c[at as usize], c[(at as usize + 1).min(n - 1)]);
            std::array::from_fn(|k| (a[k] as f32 + (b[k] as f32 - a[k] as f32) * at.fract()) as u8)
        }).collect()),
    }
}

fn place(s: &str) -> Option<&'static str> {
    let w = words(s);
    let has = |list: &[&str]| w.iter().any(|t| list.contains(&t.as_str()));
    let t = w.join(" ");
    if has(&["above", "over", "top"]) { Some("above_bar") }
    else if has(&["below", "under", "underneath", "beneath", "bottom"]) { Some("below_bar") }
    else if has(&["middle", "center", "centre"]) { Some("middle_of_screen") }
    else if ["on the bar", "on my bar", "in the bar", "inside the bar", "on it"].iter().any(|p| t.contains(p)) { Some("on_bar") }
    else if has(&["anywhere", "everywhere", "random", "randomly", "screen", "somewhere"]) { Some("anywhere") }
    else { None }
}

const PRESS: [&str; 9] = ["press", "hit", "tap", "push", "pressing", "hold", "spam", "key", "smash"];

/// The key a message says to press.
fn key(s: &str) -> Option<String> {
    let w = words(s);
    let named = |t: &str| match t {
        "spacebar" | "space" => Some("SPACE".to_string()),
        "control" | "ctrl" => Some("CTRL".into()),
        "shift" | "alt" => Some(t.to_uppercase()),
        _ => (t.len() == 1).then(|| key_name(t)).flatten(),
    };
    if w.len() <= 2 {
        return w.iter().rev().find_map(|t| named(t));
    }
    w.iter().enumerate().filter(|(_, t)| PRESS.contains(&t.as_str())).find_map(|(i, t)| {
        let after = w[i + 1..].iter().take(4).filter(|t| !["a", "the"].contains(&t.as_str())).find_map(|t| named(t));
        // "the E key"
        after.or_else(|| (t == "key" && i > 0).then(|| named(&w[i - 1])).flatten())
    })
}

fn act(s: &str) -> Option<&'static str> {
    let w = words(s);
    let has = |list: &[&str]| w.iter().any(|t| list.contains(&t.as_str()));
    if key(s).is_some() || has(&PRESS) { Some("press_key") }
    else if has(&["click", "clicking", "clicked", "clicks"]) { Some("click_it") }
    else if has(&["move", "drag", "follow", "catch", "keep", "bring", "touch"]) { Some("move_bar_to_it") }
    else { None }
}

fn says_no(s: &str) -> bool {
    let w = words(s);
    let t = w.join(" ");
    w.first().is_some_and(|f| ["no", "nah", "nope", "none", "nothing", "n", "nuh", "naw"].contains(&f.as_str()))
        || ["nothing", "thats it", "thats all", "that is all", "that is it", "all good", "just the bar", "just a normal", "just normal", "nun else", "im done", "no more"].iter().any(|p| t.contains(p))
}

fn says_yes(s: &str) -> bool {
    words(s).first().is_some_and(|f| ["yes", "yeah", "yea", "yep", "yup", "ye", "y", "sure"].contains(&f.as_str()))
}

/// The person really wrote this.
fn wrote(text: &str, part: &str) -> bool {
    let (t, p) = (words(text), words(part));
    !p.is_empty() && t.windows(p.len()).any(|w| w == p)
}

/// The name in a message that starts with it or introduces it.
fn name_in(text: &str) -> Option<String> {
    let low = text.to_lowercase();
    let from = ["called ", "named ", "name is ", "names ", "name's "].iter().filter_map(|k| low.find(k).map(|i| i + k.len())).min().unwrap_or(0);
    let rest = text.get(from..)?;
    let end = rest.find([',', '.', '\n', '!', ';', ':']).unwrap_or(rest.len());
    let mut n = rest[..end].trim();
    for stop in [" and ", " the bar", " its ", " it's ", " it ", " when ", " with ", " has ", " is "] {
        if let Some(i) = n.to_lowercase().find(stop) {
            n = n.get(..i)?.trim();
        }
    }
    let count = words(n).len();
    let chatter = ["it", "its", "the", "when", "a", "i", "u", "you", "there", "sometimes", "bar", "my", "so", "nothing", "no", "idk"];
    ((1..=4).contains(&count) && !words(n).first().is_some_and(|w| chatter.contains(&w.as_str()))).then(|| n.to_string())
}

impl Part {
    fn next(&self) -> Option<Ask> {
        if self.what.is_empty() { Some(Ask::What) }
        else if self.act.is_none() { Some(Ask::Act) }
        else if self.act == Some("press_key") && self.key.is_none() { Some(Ask::Key) }
        else if self.color.is_none() { Some(Ask::Color) }
        else if self.place.is_none() { Some(Ask::Place) }
        else { None }
    }
}

impl Talk {
    pub fn new(copy: bool, seen: &str) -> Self {
        Talk { ask: Ask::Open, name: seen.into(), bar: None, parts: vec![], closed: false, copy }
    }

    pub fn question(&self) -> (String, Input) {
        let it = self.parts.iter().find(|p| p.next().is_some()).filter(|p| !p.what.is_empty()).map_or("it".into(), |p| format!("\"{}\"", p.what));
        let choice = |q: String, c: &[&'static str]| (q, Input::Choice(c.to_vec()));
        match self.ask {
            Ask::Open if self.name.is_empty() => ("What's the rod called, and what's special about it when you reel?".into(), Input::Text),
            Ask::Open => choice(format!("What's special about {} when you reel? Tell me what shows up and what you have to do.", self.name), &["Nothing, just the bar"]),
            Ask::Name => ("What's the rod called? Write it the way your hotbar shows it, without the enchant.".into(), Input::Text),
            Ask::Special => choice("Does anything special happen while you reel? If so, what?".into(), &["No, just the bar"]),
            Ask::What => ("What shows up? A few words are enough.".into(), Input::Text),
            Ask::Color => (format!("What color is {it}?"), Input::Color),
            Ask::Place => choice(format!("Where does {it} show up?"), &["On the bar", "Above the bar", "Below the bar", "Middle of the screen", "Anywhere"]),
            Ask::Act => choice(format!("What do you have to do about {it}?"), &["Press a key", "Click it", "Move the bar to it"]),
            Ask::Key => (format!("Which key do you press for {it}?"), Input::Text),
            Ask::Bar => ("What color is the bar?".into(), Input::Color),
            Ask::More => choice("Got it. Is there anything else special?".into(), &["No, that's all"]),
            Ask::Done => ("That's everything. Check it below and create it, or tell me what's wrong.".into(), Input::Text),
        }
    }

    /// Long enough that the chatbot could find more in it than the simple rules.
    pub fn worth_asking(&self, text: &str) -> bool {
        words(text).len() > 3 && !says_no(text) && matches!(self.ask, Ask::Open | Ask::Name | Ask::Special | Ask::What | Ask::More | Ask::Done)
    }

    fn part(&mut self) -> Option<&mut Part> {
        self.parts.iter_mut().find(|p| p.next().is_some())
    }

    /// Takes in a message, and what the chatbot found in it. False if it made no sense.
    pub fn hear(&mut self, text: &str, facts: Option<Facts>) -> bool {
        let text = text.trim();
        let facts = facts.unwrap_or_default();
        let fits = match self.ask {
            Ask::Name => self.hear_name(text, &facts) | self.hear_things(text, &facts) | self.hear_bar(text, &facts),
            Ask::What if !text.is_empty() => {
                let what = text.chars().take(50).collect();
                self.part().map(|p| (p.what, p.color) = (what, colors(text).first().copied())).is_some()
            }
            Ask::Color => {
                let c = colors(text).first().copied();
                self.part().is_some_and(|p| { p.color = c; c.is_some() })
            }
            Ask::Place => {
                let at = place(text);
                self.part().is_some_and(|p| { p.place = at; at.is_some() })
            }
            Ask::Act => {
                let (a, k) = (act(text), key(text));
                self.part().is_some_and(|p| { (p.act, p.key) = (a, k); a.is_some() })
            }
            Ask::Key => {
                let k = key(text);
                self.part().is_some_and(|p| { p.key = k.clone(); k.is_some() })
            }
            Ask::Bar => { self.bar = bar_colors(text); self.bar.is_some() }
            Ask::Special | Ask::More if says_no(text) => { self.closed = true; true }
            Ask::Special | Ask::More if says_yes(text) && words(text).len() < 3 => { self.parts.push(Part::default()); true }
            Ask::Done => self.correct(text) || self.hear_things(text, &facts),
            _ => {
                let named = self.name.is_empty() && self.hear_name(text, &facts);
                let bar = self.hear_bar(text, &facts);
                let things = self.hear_things(text, &facts);
                if !things && says_no(text) {
                    self.closed = true;
                }
                // "bubbles"
                let short = !named && !bar && !things && !self.closed && self.ask != Ask::Open && (1..=5).contains(&words(text).len());
                if short {
                    self.parts.push(Part { what: text.into(), color: colors(text).first().copied(), ..Part::default() });
                }
                named || bar || things || short || self.closed
            }
        };
        self.ask = self.next();
        fits
    }

    fn next(&self) -> Ask {
        if self.name.is_empty() { Ask::Name }
        else if let Some(q) = self.parts.iter().find_map(Part::next) { q }
        else if self.parts.is_empty() && !self.closed { Ask::Special }
        else if self.bar.is_none() && !self.copy { Ask::Bar }
        else if !self.closed { Ask::More }
        else { Ask::Done }
    }

    fn hear_name(&mut self, text: &str, f: &Facts) -> bool {
        let found = Some(f.name.trim()).filter(|n| wrote(text, n) && words(n).len() <= 5).map(String::from).or_else(|| name_in(text));
        found.map(|n| self.name = n.chars().take(40).collect()).is_some()
    }

    fn hear_bar(&mut self, text: &str, f: &Facts) -> bool {
        // The sentence about the bar: "dark blue bar", "the bar is orange".
        let w = words(text);
        let near = w.iter().position(|t| t == "bar").and_then(|i| {
            let before = bar_colors(&w[i.saturating_sub(3)..i].join(" "));
            let after = w.get(i + 1).filter(|n| ["is", "goes", "looks", "color", "was"].contains(&n.as_str()))
                .and_then(|_| bar_colors(&w[i + 1..(i + 9).min(w.len())].join(" ").split(" and sometimes ").next().unwrap_or("").to_string()));
            let placed = i > 1 && ["above", "below", "under", "over", "on", "in"].iter().any(|p| w[i.saturating_sub(2)..i].iter().any(|t| t == p));
            after.or(before.filter(|_| !placed))
        });
        let found = near.or_else(|| Some(f.bar_color.as_str()).filter(|c| wrote(text, c) && w.iter().any(|t| t == "bar"))
            // The color of something else isn't the bar's.
            .filter(|c| !f.things.iter().any(|t| wrote(&t.what, c) || wrote(&t.color, c))).and_then(bar_colors));
        found.map(|c| self.bar = Some(c)).is_some()
    }

    fn hear_things(&mut self, text: &str, f: &Facts) -> bool {
        let mut found: Vec<Part> = f.things.iter().filter(|t| wrote(text, &t.what)).take(4).map(|t| Part {
            what: t.what.trim().chars().take(50).collect(),
            color: Some(t.color.as_str()).filter(|c| wrote(text, c)).and_then(|c| colors(c).first().copied()).or_else(|| colors(&t.what).first().copied()),
            place: Some(t.place.as_str()).filter(|p| wrote(text, p)).and_then(place),
            act: None,
            key: Some(t.key.as_str()).filter(|k| key(k).is_some() && wrote(text, k)).and_then(key),
        }).collect();
        // The bar, the rod and a bare color are not things that show up.
        found.retain(|p| {
            let w = words(&p.what);
            !w.iter().all(|t| ["bar", "the", "rod", "a", "normal"].contains(&t.as_str()) || !colors(t).is_empty()) && !wrote(&self.name, &p.what)
                && !(w.iter().any(|t| t == "bar") && p.key.is_none() && act(&p.what).is_none())
        });
        if found.is_empty() && (act(text).is_some() && !says_no(text) || (place(text).is_some() && !colors(text).is_empty())) {
            found.push(Part { what: clue(text), ..Part::default() });
        }
        if let [one] = found.as_mut_slice() {
            // With a single thing in the message, everything in it is about that.
            let rest = clue(text);
            one.key = key(text).or(one.key.take());
            one.act = act(text);
            one.place = place(text).or(one.place);
            one.color = one.color.or_else(|| colors(&rest).first().copied());
        }
        for p in &mut found {
            if p.key.is_some() {
                p.act = Some("press_key");
            }
        }
        found.truncate(6usize.saturating_sub(self.parts.len()));
        let any = !found.is_empty();
        self.parts.append(&mut found);
        any
    }

    /// Something is wrong with the finished rod.
    fn correct(&mut self, text: &str) -> bool {
        let w = words(text);
        let has = |t: &str| w.iter().any(|x| x == t);
        if has("bar") && place(text).is_none() {
            self.bar = bar_colors(text);
            return true; // asks for the color if it wasn't said
        }
        if has("name") || has("called") {
            return match name_in(text) {
                Some(n) => { self.name = n; true }
                None => { self.name.clear(); true }
            };
        }
        if has("remove") || has("delete") || (has("no") && self.parts.len() == 1) {
            return self.parts.pop().is_some();
        }
        if let [p] = self.parts.as_mut_slice() {
            let (k, c, at, a) = (key(text), colors(text).first().copied(), place(text), act(text));
            if w.len() < 9 && (k.is_some() || c.is_some() || at.is_some() || a.is_some()) {
                (p.key, p.color, p.place) = (k.or(p.key.take()), c.or(p.color), at.or(p.place));
                p.act = a.or(p.act);
                return true;
            }
        }
        false
    }

    /// The rod so far, once it has a name and something to show.
    pub fn draft(&self) -> Option<Draft> {
        let n = |c: Rgb| c.map(i64::from).to_vec();
        (self.ask == Ask::Done).then(|| Draft {
            name: self.name.clone(),
            bar_colors: self.bar.iter().flatten().map(|&c| n(c)).collect(),
            features: self.parts.iter().map(|p| Feature {
                what: p.what.clone(), place: p.place.unwrap_or("").into(), color: p.color.map(n).unwrap_or_default(),
                act: p.act.unwrap_or("").into(), key: p.key.clone().unwrap_or_default(),
            }).collect(),
            ..Draft::default()
        })
    }
}

/// The part of a message about the thing that shows up, without the name and the bar's color.
fn clue(text: &str) -> String {
    let piece = text.split([',', '.', ';', '\n']).flat_map(|s| s.split(" and "))
        .find(|s| !colors(s).is_empty() && !words(s).windows(2).any(|w| w[0] == "bar" && w[1] == "is") && bar_first(s))
        .unwrap_or("");
    let drop = ["sometimes", "when", "a", "an", "the", "there", "theres", "is", "its", "it", "whenever", "if"];
    let mut w: Vec<&str> = piece.split_whitespace().collect();
    while w.first().is_some_and(|f| drop.contains(&f.to_lowercase().replace('\'', "").as_str())) {
        w.remove(0);
    }
    let end = w.iter().position(|t| ["shows", "pops", "appears", "comes", "pop", "show", "appear", "spawns", "flashes", "flys", "flies", "drops", "falls", "lights"].contains(&t.to_lowercase().as_str())).unwrap_or(w.len().min(5));
    w[..end].join(" ")
}

/// Not "a dark blue bar".
fn bar_first(s: &str) -> bool {
    let w = words(s);
    !w.iter().position(|t| t == "bar").is_some_and(|i| i > 0 && !colors(&w[i - 1]).is_empty())
}
