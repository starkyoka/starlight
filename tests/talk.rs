//! Whole conversations with the rod designer, with and without the chatbot.
use starlight::{designer::*, profile::*, talk::*};
use std::time::Instant;

struct Case { says: &'static [&'static str], name: &'static str, bar: Option<Rgb>, things: &'static [(&'static str, &'static str, &'static str)] }

/// Things are: action or key, place, a word of what it is.
const CASES: [Case; 14] = [
    Case { says: &["its called Kraken Rod, the bar is dark blue and sometimes a yellow eye pops up above the bar and u gotta press E", "no thats it"], name: "Kraken Rod", bar: Some([27, 60, 129]), things: &[("E", "above_bar", "eye")] },
    Case { says: &["Driftwood Rod", "nah its just a normal white bar nothing special", "white"], name: "Driftwood Rod", bar: Some([255; 3]), things: &[] },
    Case { says: &["Storm Caller", "purple lightning shows up in the middle of the screen", "u have to click on it", "white", "no nothing else"], name: "Storm Caller", bar: Some([255; 3]), things: &[("click_it", "middle_of_screen", "lightning")] },
    Case { says: &["Apollo's Sunshot", "its an orange bar", "nothing else special"], name: "Apollo's Sunshot", bar: Some([255, 145, 35]), things: &[] },
    Case { says: &["Frost Lance. when a blue snowflake shows below the bar press Q", "its light blue", "thats all"], name: "Frost Lance", bar: Some([152, 182, 245]), things: &[("Q", "below_bar", "snowflake")] },
    Case { says: &["the rod is named Sun Piercer and it has a yellow bar", "a red sun comes up in the center and i have to hit space", "nope"], name: "Sun Piercer", bar: Some([255, 225, 40]), things: &[("SPACE", "middle_of_screen", "sun")] },
    Case { says: &["Witchwood", "theres these green skulls that fly around randomly and you gotta click them", "the bar is purple", "no"], name: "Witchwood", bar: Some([150, 60, 225]), things: &[("click_it", "anywhere", "skull")] },
    Case { says: &["Tidecaller, pink bar", "bubbles", "move the bar to them", "blue", "on the bar", "no thats all"], name: "Tidecaller", bar: Some([255, 130, 190]), things: &[("move_bar_to_it", "on_bar", "bubbles")] },
    Case { says: &["Blood Moon Rod it has a red bar and when the moon turns red above the bar you press R", "no"], name: "Blood Moon Rod", bar: Some([230, 40, 40]), things: &[("R", "above_bar", "moon")] },
    Case { says: &["Zeus Rod. a yellow bolt shows above the bar press E for it. a blue orb shows below the bar press Q for that one", "gold", "no"], name: "Zeus Rod", bar: Some([240, 190, 50]), things: &[("E", "above_bar", "bolt"), ("Q", "below_bar", "orb")] },
    Case { says: &["Volcanic", "no", "red to yellow"], name: "Volcanic", bar: Some([230, 40, 40]), things: &[] },
    Case { says: &["Plain Jane", "no", "white", "its not white bar tho", "green"], name: "Plain Jane", bar: Some([60, 200, 80]), things: &[] },
    Case { says: &["my rod is called Glacier and the only thing it does is a cyan ring pops on the bar and i tap F", "white", "nah"], name: "Glacier", bar: Some([255; 3]), things: &[("F", "on_bar", "ring")] },
    Case { says: &["Echo Rod", "you have to press G every time the orange bell flashes over the bar", "silver", "nothing else"], name: "Echo Rod", bar: Some([195, 200, 205]), things: &[("G", "above_bar", "bell")] },
];

/// Written after the rules were finished, in other people's styles. Don't tune the rules to these.
const FRESH: [Case; 12] = [
    Case { says: &["Ok so this one is the Nightfall Scythe. During the reel, grey ghosts float up over the bar and you need to hit T before they vanish. The bar itself is dark purple.", "no"], name: "Nightfall Scythe", bar: Some([82, 33, 123]), things: &[("T", "above_bar", "ghost")] },
    Case { says: &["coral crusher", "pink corals pop up under the bar, press V", "teal", "nope thats everything"], name: "coral crusher", bar: Some([30, 150, 150]), things: &[("V", "below_bar", "coral")] },
    Case { says: &["Its the Thunder Rod! whenever a yellow spark appears in the middle u click it, and the bar is blue", "no"], name: "Thunder Rod", bar: Some([50, 110, 235]), things: &[("click_it", "middle_of_screen", "spark")] },
    Case { says: &["Jade Hook", "green gems fall on the bar, you gotta get the bar on top of them", "on the bar", "green", "no"], name: "Jade Hook", bar: Some([60, 200, 80]), things: &[("move_bar_to_it", "on_bar", "gem")] },
    Case { says: &["Abyss Rod. Red eyes show above the bar, press Z. White teeth show below the bar, press X.", "black", "no"], name: "Abyss Rod", bar: Some([15, 15, 18]), things: &[("Z", "above_bar", "eyes"), ("X", "below_bar", "teeth")] },
    Case { says: &["Honeycomb", "yeah", "orange bee", "click it", "anywhere", "gold", "no"], name: "Honeycomb", bar: Some([240, 190, 50]), things: &[("click_it", "anywhere", "bee")] },
    Case { says: &["Marrow rod, nothing special about it at all, bar is white"], name: "Marrow rod", bar: Some([255; 3]), things: &[] },
    Case { says: &["my rod is the Solar Flare and there is a red flare above the bar. shift makes it go away", "press shift", "orange", "no"], name: "Solar Flare", bar: Some([255, 145, 35]), things: &[("SHIFT", "above_bar", "flare")] },
    Case { says: &["Cinder", "when it says NOW in red letters in the center i spam space", "the bar is gray", "nah"], name: "Cinder", bar: Some([130, 130, 135]), things: &[("SPACE", "middle_of_screen", "")] },
    Case { says: &["Lotus Rod it got a pink bar and lotus flowers that bloom below it, they are white and i press C when they bloom", "no"], name: "Lotus Rod", bar: Some([255, 130, 190]), things: &[("C", "below_bar", "lotus")] },
    Case { says: &["Obsidian Edge", "no its plain", "black and red", "no"], name: "Obsidian Edge", bar: Some([15, 15, 18]), things: &[] },
    Case { says: &["Rod of the Tides", "a big cyan wave goes across the screen and you have to press B", "white", "no"], name: "Rod of the Tides", bar: Some([255; 3]), things: &[("B", "anywhere", "wave")] },
];

fn run(cases: &[Case], bot: Option<&Bot>, show: bool) -> usize {
    let (mut right, mut slow) = (0, 0f32);
    for c in cases {
        let mut t = Talk::new(false, "");
        let mut log = vec![];
        for s in c.says {
            let q = t.question().0;
            let began = Instant::now();
            let facts = bot.filter(|_| t.worth_asking(s)).and_then(|b| b.find(&q, s).map_err(|e| println!("! {e}")).ok());
            slow = slow.max(began.elapsed().as_secs_f32());
            log.push(format!("  < {q}\n  > {s}   {facts:?}"));
            t.hear(s, facts);
        }
        log.push(format!("  < {}", t.question().0));
        let d = t.draft();
        let ok = d.as_ref().is_some_and(|d| {
            let (p, left) = d.build(&builtin(), None);
            left.is_empty() && p.name == c.name && c.bar.is_none_or(|b| p.bar_colors[0] == b) && d.features.len() == c.things.len()
                && d.features.iter().zip(c.things).all(|(f, w)| (f.act == w.0 || f.key == w.0) && f.place == w.1 && f.what.to_lowercase().contains(w.2))
        });
        right += ok as usize;
        if !ok && show { println!("WRONG {}\n{}\n  {d:?}", c.name, log.join("\n")); }
    }
    println!("{right} of {} right, slowest answer {slow:.1} s", cases.len());
    right
}

#[test]
fn conversations_work_without_a_chatbot() {
    assert!(run(&CASES, None, true) >= 12);
    println!("fresh:");
    run(&FRESH, None, false);
}

#[test]
fn a_chatbot_cannot_make_things_up() {
    let lie = Facts { name: "Dragon".into(), bar_color: "red".into(), things: vec![Thing { what: "red bar".into(), color: "green".into(), place: "above".into(), key: "R".into() }, Thing { what: "dragon".into(), ..Thing::default() }] };
    let mut t = Talk::new(false, "");
    t.hear("Driftwood", Some(lie.clone()));
    t.hear("no just the bar", Some(lie));
    t.hear("white", None);
    let d = t.draft().unwrap();
    assert_eq!((d.name.as_str(), d.bar_colors, d.features.len()), ("Driftwood", vec![vec![255, 255, 255]], 0));
}

/// CHAT_DIR=... cargo test --release --test talk -- --ignored --nocapture
#[test]
#[ignore]
fn conversations_with_the_packed_chatbot() {
    let bot = Bot::packed(std::path::Path::new(&std::env::var("CHAT_DIR").unwrap())).unwrap();
    run(&CASES, Some(&bot), true);
    println!("fresh:");
    run(&FRESH, Some(&bot), true);
}
