//! What's read from the wiki's pages, and that the real ones can be read.
use starlight::{hotbar, wiki::{self, Facts}};

fn page(control: &str, lines: &[&str]) -> String {
    format!("{{{{RodInfobox\n|luck          = 85\n|control       = {control}\n|ability       = 1\n}}}}\nDodge this, it isn't an ability.\n== Ability ==\n{{{{Ability\n{}\n}}}}\n== Notes ==\n", lines.join("\n"))
}

#[test]
fn mechanics_are_read_from_a_page() {
    let plain = Facts::read(&page("-0.05", &["|mutation1 = '''30%''' chance for {{Mutation|Frostbitten|val=1}}"]));
    assert_eq!(plain, Facts { control: Some(-0.05), ..Facts::default() });
    assert!((plain.width().unwrap() - 0.25).abs() < 0.001 && plain.notes().is_empty());
    let f = Facts::read(&page("0.23", &["|mechanic1 = Past '''40%''' progress, the minigame's input is inverted."]));
    assert!(f.flips && f.charge.is_none());
    let f = Facts::read(&page("0.15", &["|mechanic1.2 = The '''Charge''' drops once it's '''100%'''.", "|mechanic1.5 = If the input is released while '''Charge''' is over '''80%''' of the meter, grants '''+15%''' Progress."]));
    assert_eq!(f.charge, Some(0.8));
    assert!(Facts::read(&page("0", &["|mechanic2.2 = '''+4%''' Progress for each dodge."])).dodge);
    assert!(Facts::read(&page("0", &["|mechanic1.1 = Falling Presents caught with the fishing bar grant Progress."])).catch);
    assert!(Facts::read(&page("0", &["|mechanic1.1 = The control bar gradually decreases in size."])).width().is_none());
    assert_eq!(Facts::read(""), Facts::default());
}

#[test]
fn other_wordings_are_understood() {
    let read = |l: &str| Facts::read(&page("0", &[l]));
    assert!(read("|mechanic1.1 = A leaf is collected when the Control Bar passes over.").catch);
    assert!(read("|mechanic1 = '''Shells''' fall every '''4''' seconds, grabbing one grants '''+6%''' Progress.").catch);
    assert!(read("|mechanic1.1 = Reduces Control by '''10%''' of its current value").resizes);
    assert!(read("|mechanic1.2 = '''{{Stat|-66%}}''' Control for '''0.3''' seconds").resizes);
    assert!(!read("|mechanic1 = A '''Ball''' begins bouncing on the control bar").resizes);
    assert!(read("|mechanic1 = Each cast hooks 2 fish, triggering two simultaneous fishing minigames.").beyond.is_some());
    // What's built in stays when the page's words aren't understood.
    assert!(wiki::remember("Turkey-Leg Line", "nothing").catch && wiki::known("Turkey-Leg Line").unwrap().catch);
}

/// Every rod, alone and with every enchant in front of it.
#[test]
fn no_rod_is_taken_for_another() {
    let mut lines = include_str!("../rods-builtin/names.txt").lines().map(|l| l.trim().split('|').collect::<Vec<_>>());
    let (rods, enchants) = (lines.next().unwrap(), lines.next().unwrap());
    std::thread::scope(|s| for part in rods.chunks(rods.len() / 6 + 1) {
        let enchants = &enchants;
        s.spawn(move || for r in part {
            assert_eq!(hotbar::known_name(r), Some(*r));
            for e in enchants { assert_eq!(hotbar::known_name(&format!("{e} {r}")), Some(*r), "{e} {r}"); }
        });
    });
}

#[test]
fn important_rods_are_known_without_internet() {
    assert!(wiki::known("Dreambreaker").unwrap().flips);
    assert_eq!(wiki::known("Maelstrom").unwrap().charge, Some(0.8));
    assert!(wiki::known("MiguRod").unwrap().dodge && wiki::known("Kraken Rod").is_none() && wiki::known("Chee").is_none());
}

#[test]
fn a_rod_the_wiki_got_later_is_a_known_name() {
    assert_eq!(hotbar::known_name("Lucky Brandnewest Rod"), None);
    hotbar::add_names(&["Brandnewest Rod".into(), "Kraken Rod".into()]);
    assert_eq!(hotbar::known_name("Lucky Brandnewest Rod"), Some("Brandnewest Rod"));
    assert_eq!(hotbar::known_name("Tryhard Kraken Rod"), Some("Kraken Rod"));
}

#[test]
fn only_old_rods_that_contradict_the_wiki_are_learned_again() {
    use starlight::profile::{Profile, Shape};
    let rod = |made, width| Profile { made, shape: Some(Shape { width, looks: vec![] }), ..Default::default() };
    let wiki = wiki::known("Polaris Serenade").unwrap().width();
    assert!((wiki.unwrap() - 0.7).abs() < 0.001);
    assert!(rod(0, 0.404).doubtful(wiki) && !rod(3, 0.404).doubtful(wiki) && !rod(0, 0.66).doubtful(wiki) && !rod(0, 0.404).doubtful(None));
}

/// Asks the real wiki: cargo test --release --test wiki the_real -- --ignored --nocapture
#[test]
#[ignore]
fn the_real_wiki_answers() {
    let all = wiki::rods().unwrap();
    println!("{} rods", all.len());
    for name in ["Dreambreaker", "Maelstrom", "Cupid's Bow", "MiguRod", "Meteoric Rod", "Requiem", "Santa's Miracle Rod", "Luminescent Oath", "Nates Blade", "Polaris Serenade", "Tranquility Rod", "Remembrance", "Record Breaker", "Kraken Rod"] {
        let f = Facts::read(&wiki::page(name).unwrap());
        println!("{name}: {f:?}");
        if let Some(k) = wiki::known(name) { assert_eq!((f.control, f.flips, f.charge, f.mash, f.catch, f.dodge, f.beyond), (k.control, k.flips, k.charge, k.mash, k.catch, k.dodge, k.beyond), "{name}"); }
    }
    assert!(all.len() > 250 && wiki::page("No Such Rod At All").is_none());
}
