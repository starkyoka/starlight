//! Reads the equipped rod's name from the hotbar and notices the equipment bag.
use crate::{profile::Region, vision::Frame};

/// Where the hotbar's names can be, and how much to enlarge them for reading.
pub const STRIP: Region = [0.25, 0.85, 0.75, 1.0];
pub const ZOOM: usize = 2;
pub const WINDOW: Region = [0.0, 0.0, 1.0, 1.0];

/// A word on screen and its box in pixels of the frame it was read from.
#[derive(Clone, Debug)]
pub struct Word {
    pub text: String,
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl Word {
    fn mid(&self) -> f32 {
        (self.x0 + self.x1) / 2.0
    }
}

fn plain(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let next = (corner + (x != *y) as usize).min(row[j] + 1).min(row[j + 1] + 1);
            corner = std::mem::replace(&mut row[j + 1], next);
        }
    }
    row[b.len()]
}

/// The same word, allowing a misread letter in five.
fn alike(seen: &str, want: &str) -> bool {
    seen == want || distance(seen, want) <= want.chars().count() / 5
}

/// Which name is in the hotbar, and the middle of its slot in pixels. Names wrap
/// over lines inside a slot, so all their words must share one slot.
pub fn find_rod<'a>(words: &[Word], names: impl Iterator<Item = &'a str>) -> Option<(usize, f32)> {
    const SLOT: f32 = 45.0;
    let seen: Vec<(String, f32)> = words.iter().map(|w| (plain(&w.text), w.mid())).collect();
    names.enumerate()
        .filter_map(|(i, name)| {
            let want: Vec<String> = name.split_whitespace().map(plain).filter(|w| !w.is_empty() && w != "rod").collect();
            let first = want.first()?;
            seen.iter().filter(|(t, _)| alike(t, first)).find_map(|&(_, x)| {
                want.iter().all(|w| seen.iter().any(|(t, at)| (at - x).abs() < SLOT && alike(t, w)))
                    .then_some((i, x, want.iter().map(String::len).sum::<usize>()))
            })
        })
        // "Verdant Oath" must win over a rod that would just be called "Oath".
        // The first of equals, so the person's own version of a rod wins.
        .max_by_key(|m| (m.2, std::cmp::Reverse(m.0)))
        .map(|(i, x, _)| (i, x))
}

/// Rods the wiki has that came after the list below was made.
static NEWER: std::sync::RwLock<Vec<&'static str>> = std::sync::RwLock::new(vec![]);

/// Adds rods to the known ones.
pub fn add_names(names: &[String]) {
    let known = lists().0;
    let new: Vec<&'static str> = names.iter().filter(|n| !known.iter().any(|k| parts(k) == parts(n))).map(|n| &*Box::leak(n.clone().into_boxed_str())).collect();
    NEWER.write().unwrap().extend(new);
}

/// Every rod in the game and every enchant, from the Fisch wiki on 2027-01-01.
fn lists() -> (Vec<&'static str>, Vec<&'static str>) {
    let mut lines = include_str!("../rods-builtin/names.txt").lines().map(|l| l.trim().split('|').collect());
    let (mut rods, enchants): (Vec<&str>, Vec<&str>) = (lines.next().unwrap_or_default(), lines.next().unwrap_or_default());
    rods.extend(NEWER.read().unwrap().iter());
    (rods, enchants)
}

/// The words of a name in lower case. "Rod", "of" and "the" say nothing.
fn parts(name: &str) -> Vec<String> {
    let all: Vec<String> = name.split(|c: char| c.is_whitespace() || c == '-').map(plain).filter(|w| !w.is_empty()).collect();
    let some: Vec<String> = all.iter().filter(|w| !["rod", "of", "the"].contains(&w.as_str())).cloned().collect();
    if some.is_empty() { all } else { some }
}

/// The name the game gives the rod in `text`, without an enchant in front of it.
pub fn known_name(text: &str) -> Option<&'static str> {
    let words: Vec<Word> = text.split_whitespace().map(|t| Word { text: t.into(), x0: 0.0, y0: 0.0, x1: 1.0, y1: 1.0 }).collect();
    official(&words).map(|f| f.0)
}

/// The rod in the hotbar by its name in the game, and the middle of its slot in pixels.
pub fn official(words: &[Word]) -> Option<(&'static str, f32)> {
    let (rods, enchants) = lists();
    // Text with a hyphen can be read as one word or as two.
    let words: Vec<Word> = words.iter().flat_map(|w| {
        w.text.split('-').filter(|t| !plain(t).is_empty()).map(|t| Word { text: t.into(), ..w.clone() }).collect::<Vec<_>>()
    }).collect();
    // The enchant is in front of the name. Some enchants are also called like a rod,
    // so what's behind them goes first.
    let bare: Vec<Word> = words.iter().enumerate().filter(|(i, w)| {
        let mut before: Vec<(f32, usize)> = words.iter().enumerate().filter(|(j, q)| (q.mid() - w.mid()).abs() < 45.0 && q.text.chars().any(char::is_alphabetic) && (q.y0 + 4.0 < w.y0 || ((q.y0 - w.y0).abs() <= 4.0 && j < i))).map(|(j, q)| (q.y0, j)).collect();
        before.sort_by(|a, b| if (a.0 - b.0).abs() <= 4.0 { a.1.cmp(&b.1) } else { a.0.total_cmp(&b.0) });
        // An enchant can have two words, like "Sea King".
        let so_far: Vec<String> = before.iter().map(|b| plain(&words[b.1].text)).chain([plain(&w.text)]).collect();
        !enchants.iter().map(|e| parts(e)).any(|e| {
            if so_far.len() == 1 { e.iter().any(|e| alike(&so_far[0], e)) } else { so_far.len() <= e.len() && so_far.iter().zip(&e).all(|(s, e)| alike(s, e)) }
        })
    }).map(|(_, w)| w.clone()).collect();
    let find = |words: &[Word]| {
        rods.iter().filter_map(|name| {
            let want = parts(name);
            let seen: Vec<(String, f32)> = words.iter().map(|w| (plain(&w.text), w.mid())).collect();
            seen.iter().filter(|(t, _)| alike(t, &want[0])).find_map(|&(_, x)| {
                want.iter().all(|w| seen.iter().any(|(t, at)| (at - x).abs() < 45.0 && alike(t, w))).then_some((*name, x))
            }).map(|f| (want.iter().map(String::len).sum::<usize>(), f))
        }).max_by_key(|m| m.0).map(|m| m.1)
    };
    // The whole text can be a rod's name, even if it starts like an enchant: "Santa's Wishkeeper".
    let all = |f: &(&'static str, f32)| {
        let want = parts(f.0);
        words.iter().map(|w| plain(&w.text)).filter(|t| t.chars().filter(|c| c.is_alphabetic()).count() >= 3 && !["rod", "the"].contains(&t.as_str())).all(|t| want.iter().any(|w| alike(&t, w)))
    };
    // "Santa Wingkeeper" is nearly that too, so the one with fewer wrong letters is right.
    let wrong = |f: &(&'static str, f32)| -> usize {
        parts(f.0).iter().map(|w| words.iter().map(|q| distance(&plain(&q.text), w)).min().unwrap_or(w.len())).sum()
    };
    match (find(&words).filter(all), find(&bare)) {
        (Some(a), Some(b)) => Some(if wrong(&b) < wrong(&a) { b } else { a }),
        (a, b) => a.or(b),
    }
}

/// Which of the person's rods has this name in the game. Ours have shorter names here and there.
pub fn same_rod<'a>(name: &str, mut ours: impl Iterator<Item = &'a str>) -> Option<usize> {
    let full = parts(name);
    ours.position(|o| {
        if o.starts_with("My ") {
            return false; // a copy to play with, used when it's chosen
        }
        let own = parts(known_name(o).unwrap_or(o));
        own == full || (!own.is_empty() && own.iter().all(|w| full.contains(w)) && known_name(o).is_none())
    })
}

/// The words in the hotbar's first slot, where the rod is. Nothing else on screen counts:
/// a notice, a bait or an item can have the name of a rod too.
pub fn first_slot(f: &Frame, words: &[Word]) -> Vec<Word> {
    let bag = |w: &&Word| alike(&plain(&w.text), "equipment");
    let Some(e) = words.iter().find(bag) else { return vec![] };
    // The bag's slot says how wide a slot is and how high the hotbar sits.
    let pitch = ((e.x1 - e.x0) * 1.12).clamp(62.0, 130.0);
    let high = words.iter().filter(|w| (w.mid() - e.mid()).abs() < pitch / 2.0 && plain(&w.text) == "bag").map(|w| w.y1).fold(e.y1, f32::max);
    let level = (e.y0 + high) / 2.0;
    let slot = |k: usize| -> Vec<Word> {
        let x = e.mid() - pitch * k as f32;
        words.iter().filter(|w| (w.mid() - x).abs() < pitch * 0.55 && ((w.y0 + w.y1) / 2.0 - level).abs() < pitch * 0.45 && w.text.chars().any(char::is_alphabetic)).cloned().collect()
    };
    let mut found = slot(1);
    // The hotbar is in the middle of the window and has nine slots at most.
    for k in 2..9 {
        let next = slot(k);
        if next.is_empty() || e.mid() - pitch * (k as f32) < f.w as f32 / 2.0 - pitch * 4.6 {
            break;
        }
        found = next;
    }
    found
}

/// The rod in the first slot by its name in the game, from its white words if it has any.
pub fn rod_in_hand(f: &Frame, slot: &[Word]) -> Option<(&'static str, f32)> {
    let white: Vec<Word> = slot.iter().filter(|w| white_text(f, w)).cloned().collect();
    official(&white).or_else(|| official(slot))
}

/// The hotbar is on screen. It's gone while a reel is open.
pub fn visible(words: &[Word]) -> bool {
    words.iter().any(|w| alike(&plain(&w.text), "equipment"))
}

/// The text in the first slot when it's no rod in `names`, or None when it's
/// unreadable or may just be a badly read known rod.
pub fn unknown_rod<'a>(f: &Frame, words: &[Word], names: impl Iterator<Item = &'a str>) -> Option<String> {
    let letters = |w: &Word| plain(&w.text).chars().filter(|c| c.is_alphabetic()).count();
    let named: Vec<&Word> = words.iter().filter(|w| letters(w) >= 2).collect();
    // The bag is always in the hotbar. Without it this isn't the hotbar.
    let bag = named.iter().find(|w| alike(&plain(&w.text), "equipment"))?.mid();
    let left = named.iter().filter(|w| letters(w) >= 3).map(|w| w.mid()).fold(f32::MAX, f32::min);
    // Words of one name can sit side by side, up to halfway to the next slot.
    let mut slot: Vec<&&Word> = named.iter().filter(|w| w.mid() < left + ((bag - left) * 0.62).clamp(32.0, 48.0)).collect();
    // The enchant above the name has a color. Names are white.
    if slot.iter().any(|w| letters(w) >= 3 && white_text(f, w)) {
        slot.retain(|w| white_text(f, w));
    }
    if slot.iter().any(|w| alike(&plain(&w.text), "equipment")) {
        return None; // the first slot couldn't be read, or is empty
    }
    // An enchant can be white too.
    let top = slot.iter().map(|w| w.y0).fold(f32::MAX, f32::min);
    let enchants = lists().1;
    if slot.iter().any(|w| w.y0 > top + 4.0) {
        slot.retain(|w| w.y0 > top + 4.0 || !enchants.iter().flat_map(|e| parts(e)).any(|e| alike(&plain(&w.text), &e)));
    }
    // Line by line, left to right.
    let tall = slot.iter().map(|w| w.y1 - w.y0).fold(1.0, f32::max);
    slot.sort_by(|a, b| if (a.y0 - b.y0).abs() < tall * 0.6 { a.x0.total_cmp(&b.x0) } else { a.y0.total_cmp(&b.y0) });
    let text = slot.iter().map(|w| w.text.trim_matches(|c: char| !c.is_alphanumeric())).collect::<Vec<_>>().join(" ");
    let seen = plain(&text);
    // Most of a known name, a little misread, isn't a new rod. What's left of an enchant can be in front of it.
    let tails: Vec<String> = (0..slot.len()).map(|i| slot[i..].iter().map(|w| plain(&w.text)).collect()).collect();
    let close = names.map(plain).any(|n| tails.iter().any(|t| distance(t, &n) * 3 <= n.chars().count()));
    (!close && seen.chars().count() >= 3).then_some(text)
}

/// The brightest pixels of a word are its letters.
fn white_text(f: &Frame, w: &Word) -> bool {
    let (mut white, mut colored) = (0, 0);
    for y in w.y0.max(0.0) as usize..(w.y1.max(0.0) as usize).min(f.h) {
        for x in w.x0.max(0.0) as usize..(w.x1.max(0.0) as usize).min(f.w) {
            let c = f.rgb(x, y);
            let (hi, lo) = (c.into_iter().max().unwrap_or(0), c.into_iter().min().unwrap_or(0));
            if hi > 190 {
                if lo > hi / 5 * 4 { white += 1 } else { colored += 1 }
            }
        }
    }
    white > colored
}

/// The equipment bag's window is open. Its words together appear nowhere else.
pub fn bag_open(words: &[Word]) -> bool {
    const SIGNS: [&str; 9] = ["search", "fishing", "rods", "baits", "bobbers", "unlocked", "equip", "equipped", "unequip"];
    let seen: Vec<String> = words.iter().map(|w| plain(&w.text)).collect();
    SIGNS.iter().filter(|s| seen.iter().any(|t| t == *s)).count() >= 4
}

/// Another slot than the one around `x` has the white outline of a held tool.
pub fn holding_another(f: &Frame, x: f32) -> bool {
    let tall = |c: usize| {
        let (mut run, mut best) = (0, 0);
        for y in 0..f.h {
            run = if f.rgb(c, y).iter().all(|&v| v > 215) { run + 1 } else { 0 };
            best = best.max(run);
        }
        (45..=90).contains(&best)
    };
    let mut sides: Vec<usize> = vec![];
    for c in (0..f.w).filter(|&c| tall(c)) {
        if sides.last().is_none_or(|&s| c > s + 4) {
            sides.push(c);
        }
    }
    let boxes: Vec<_> = sides.iter().flat_map(|&a| sides.iter().map(move |&b| (a, b)))
        .filter(|&(a, b)| b > a && (50..=90).contains(&(b - a))).collect();
    !boxes.is_empty() && !boxes.iter().any(|&(a, b)| (a as f32..=b as f32).contains(&x))
}
