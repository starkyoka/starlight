//! The rod designer's screen.
use crate::{fade, mix, title, App, DIM, TEXT};
use eframe::egui::{self, vec2, Align, Color32, Layout, RichText};
use starlight::{designer::{explain, Bot, Line}, profile::{self, Custom, Profile}, talk::{Facts, Input, Talk}};
use std::{sync::mpsc::{channel, Receiver, Sender}, thread::{self, JoinHandle}};

enum News {
    Progress(f32),
    Ready,
    Missing(String),
    /// What it found in the last message, if it's there.
    Found(Option<Facts>),
}

#[derive(PartialEq)]
enum Stage {
    Choose,
    Copy,
    Talk,
}

pub struct Chat {
    stage: Stage,
    base: Option<Profile>,
    /// What the hotbar said, when that's why the chat is open.
    seen: String,
    lines: Vec<Line>,
    talk: Talk,
    input: String,
    color: [u8; 3],
    /// A message the chatbot is still reading.
    waiting: Option<String>,
    /// None until the chatbot has started, or couldn't.
    bot: Option<Result<(), String>>,
    progress: Option<f32>,
    tell: Option<Sender<(String, String)>>,
    news: Option<Receiver<News>>,
    worker: Option<JoinHandle<()>>,
}

impl Chat {
    pub fn new(seen: String) -> Self {
        Chat {
            stage: Stage::Choose, base: None, talk: Talk::new(false, &seen), seen, lines: vec![], input: String::new(), color: [120, 200, 255],
            waiting: None, bot: None, progress: None, tell: None, news: None, worker: None,
        }
    }

    /// For looking at the screen: a talk that's done.
    pub fn example(ctx: &egui::Context) -> Self {
        let mut c = Self::new("Kraken Rod".into());
        c.begin(None, ctx);
        for s in ["a yellow eye pops up above the bar and u gotta press E", "dark blue", "no thats it"] {
            c.say("user", s);
            c.hear(s, None);
        }
        c
    }

    /// A message that really goes through the chatbot.
    pub fn live(ctx: &egui::Context) -> Self {
        let mut c = Self::new("Zeus Rod".into());
        c.begin(None, ctx);
        c.send("a yellow bolt shows above the bar press E for it. a blue orb shows below the bar press Q for that one".into());
        c
    }

    /// Closes the chatbot too.
    pub fn close(mut self) -> Option<JoinHandle<()>> {
        self.tell = None;
        self.worker.take()
    }

    fn say(&mut self, role: &str, text: impl Into<String>) {
        self.lines.push(Line { role: role.into(), content: text.into() });
    }

    fn begin(&mut self, base: Option<Profile>, ctx: &egui::Context) {
        self.stage = Stage::Talk;
        self.talk = Talk::new(base.is_some(), &self.seen);
        if let Some(b) = &base {
            let hello = format!("Let's make your own version of {}. I'll keep its bar and add what's different.", b.name);
            self.say("assistant", hello);
        }
        self.base = base;
        self.say("assistant", self.talk.question().0);
        let ((tell, asked), (report, news)) = (channel::<(String, String)>(), channel::<News>());
        (self.tell, self.news) = (Some(tell), Some(news));
        let ctx = ctx.clone();
        self.worker = Some(thread::spawn(move || {
            let tell = |n: News| { let _ = report.send(n); ctx.request_repaint(); };
            let bot = Bot::open(|p| tell(News::Progress(p)));
            tell(match &bot { Ok(_) => News::Ready, Err(e) => News::Missing(e.clone()) });
            while let Ok((question, text)) = asked.recv() {
                tell(News::Found(bot.as_ref().ok().and_then(|b| b.find(&question, &text).ok())));
            }
        }));
    }

    fn listen(&mut self) {
        let Some(news) = self.news.take() else { return };
        while let Ok(n) = news.try_recv() {
            match n {
                News::Progress(p) => self.progress = Some(p),
                News::Ready => (self.bot, self.progress) = (Some(Ok(())), None),
                News::Missing(why) => (self.bot, self.progress) = (Some(Err(why)), None),
                News::Found(facts) => if let Some(text) = self.waiting.take() { self.hear(&text, facts) },
            }
        }
        self.news = Some(news);
    }

    fn hear(&mut self, text: &str, facts: Option<Facts>) {
        let fits = self.talk.hear(text, facts);
        let q = self.talk.question().0;
        self.say("assistant", if fits { q } else { format!("I didn't get that. {q}") });
    }

    fn send(&mut self, text: String) {
        let text = text.trim().to_string();
        if text.is_empty() || self.waiting.is_some() {
            return;
        }
        self.say("user", &text);
        self.input.clear();
        let missing = matches!(self.bot, Some(Err(_)));
        if !missing && self.talk.worth_asking(&text) {
            if let Some(t) = &self.tell {
                if t.send((self.talk.question().0, text.clone())).is_ok() {
                    self.waiting = Some(text);
                    return;
                }
            }
        }
        self.hear(&text, None);
    }
}

fn big(ui: &mut egui::Ui, name: &str, about: &str) -> bool {
    let text = format!("{name}\n{about}");
    let mut job = egui::text::LayoutJob::default();
    let (head, rest) = text.split_once('\n').unwrap();
    job.append(head, 0.0, egui::TextFormat { font_id: title(16.0), color: Color32::WHITE, ..Default::default() });
    job.append(&format!("\n{rest}"), 0.0, egui::TextFormat { font_id: egui::FontId::proportional(13.5), color: DIM, ..Default::default() });
    ui.add(egui::Button::new(job).min_size(vec2(ui.available_width().min(460.0), 58.0))).clicked()
}

impl App {
    pub fn chat_tab(&mut self, ui: &mut egui::Ui, accent: Color32) {
        let Some(mut c) = self.chat.take() else { return };
        c.listen();
        let mut open = true;
        match c.stage {
            Stage::Choose => {
                if !c.seen.is_empty() {
                    ui.label(format!("\"{}\" isn't in your rods yet.", c.seen));
                }
                ui.label("If it only has a plain bar, Auto Rod can usually fish with it already. This is for rods with something of their own.");
                ui.add_space(6.0);
                if big(ui, "Record me fishing", "Catch a fish or two yourself, and the macro is made from that.") {
                    self.new_name = if c.seen.is_empty() { format!("My rod {}", self.custom.len() + 1) } else { c.seen.clone() };
                    self.leaving.extend(c.close());
                    self.record(ui.ctx());
                    return;
                }
                if big(ui, "Design a new rod", "Describe it in a chat, and the rod is made for you.") {
                    c.begin(None, ui.ctx());
                }
                if big(ui, "Customize one I have", "Start from a rod in your list and say what's different.") {
                    c.stage = Stage::Copy;
                }
                if big(ui, "Set it up by hand", "Capture a catch and click the colors yourself.") {
                    let name = if c.seen.is_empty() { format!("My rod {}", self.custom.len() + 1) } else { c.seen.clone() };
                    self.add_custom(Profile { name, ..Profile::default() });
                    open = false;
                }
            }
            Stage::Copy => {
                ui.label("Which rod is it most like?");
                let rods: Vec<Profile> = self.order.iter().map(|&s| self.rod(s).clone()).collect();
                egui::ScrollArea::vertical().max_height(ui.available_height() - 44.0).show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for p in &rods {
                            if ui.button(&p.name).clicked() {
                                c.begin(Some(p.clone()), ui.ctx());
                            }
                        }
                    });
                });
            }
            Stage::Talk => open = self.talk(ui, &mut c, accent),
        }
        ui.add_space(4.0);
        if open && ui.button("Cancel").clicked() {
            open = false;
        }
        if open {
            self.chat = Some(c);
        } else {
            self.leaving.extend(c.close());
        }
    }

    /// Returns false once the rod has been made.
    fn talk(&mut self, ui: &mut egui::Ui, c: &mut Chat, accent: Color32) -> bool {
        let about = match (&c.bot, c.progress) {
            (None, Some(p)) => format!("Unpacking the chatbot, only this once: {:.0}%", p * 100.0),
            (None, None) => "Starting the chatbot on your PC...".into(),
            (Some(Ok(())), _) => "This runs on your PC. Nothing you write leaves it.".into(),
            (Some(Err(_)), _) => "The chatbot isn't available, so keep your answers short and simple.".into(),
        };
        let line = ui.label(RichText::new(about).color(DIM));
        if let Some(Err(why)) = &c.bot {
            line.on_hover_text(why);
        }
        let made = c.talk.draft().map(|d| d.build(&self.builtin, c.base.as_ref()));
        let room = if made.is_some() { 218.0 } else { 124.0 };
        egui::ScrollArea::vertical().stick_to_bottom(true).auto_shrink(false).max_height((ui.available_height() - room).max(80.0)).show(ui, |ui| {
            for l in &c.lines {
                let mine = l.role == "user";
                let side = if mine { Align::Max } else { Align::Min };
                ui.with_layout(Layout::top_down(side), |ui| {
                    if l.role == "note" {
                        ui.label(RichText::new(&l.content).color(Color32::from_rgb(255, 215, 120)));
                        return;
                    }
                    let fill = if mine { fade(accent, 0.32) } else { Color32::from_rgba_unmultiplied(190, 185, 255, 16) };
                    egui::Frame::NONE.fill(fill).corner_radius(12.0).inner_margin(10.0).show(ui, |ui| {
                        ui.set_max_width(460.0);
                        ui.label(RichText::new(&l.content).color(if mine { Color32::WHITE } else { TEXT }));
                    });
                });
            }
            if c.waiting.is_some() {
                ui.horizontal(|ui| { ui.spinner(); ui.label(RichText::new("Thinking...").color(DIM)); });
            }
        });
        if let Some((p, left_out)) = made {
            let mut done = false;
            egui::Frame::NONE.fill(mix(Color32::from_rgb(16, 15, 38), accent, 0.12)).corner_radius(12.0).inner_margin(10.0).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&p.name).font(title(16.0)).color(Color32::WHITE));
                    for q in p.bar_colors.iter().take(8) {
                        let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), egui::Sense::hover());
                        ui.painter().rect_filled(r, 3.0, Color32::from_rgb(q[0], q[1], q[2]));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        done = ui.button(RichText::new("Create this rod").color(Color32::WHITE)).clicked();
                    });
                });
                egui::ScrollArea::vertical().max_height(54.0).id_salt("made").show(ui, |ui| {
                    if p.extras.is_empty() {
                        ui.label("Follows the fish with the bar. Nothing special.");
                    }
                    for e in &p.extras {
                        ui.label(format!("{}: {}.", e.name, explain(e)));
                    }
                    for l in &left_out {
                        ui.label(RichText::new(format!("Left out, because it isn't clear: {l}")).color(Color32::from_rgb(255, 215, 120)));
                    }
                });
            });
            if done {
                self.add_custom(p);
                let i = self.custom.len() - 1;
                self.message = match profile::save_custom(&mut self.custom[i]) {
                    Ok(()) => "Created. Capture one catch to match its exact colors.".into(),
                    Err(e) => format!("Couldn't save: {e}"),
                };
                self.save_settings();
                return false;
            }
        }
        let ready = c.waiting.is_none();
        let mut send = None;
        ui.add_enabled_ui(ready, |ui| ui.horizontal_wrapped(|ui| match c.talk.question().1 {
            Input::Text => {}
            Input::Color => {
                ui.color_edit_button_srgb(&mut c.color);
                if ui.button("Use this color").clicked() {
                    send = Some(format!("#{:02X}{:02X}{:02X}", c.color[0], c.color[1], c.color[2]));
                }
            }
            Input::Choice(list) => for t in list {
                if ui.button(t).clicked() { send = Some(t.into()); }
            },
        }));
        ui.horizontal(|ui| {
            let w = ui.available_width() - 80.0;
            let edit = ui.add_enabled(ready, egui::TextEdit::singleline(&mut c.input).desired_width(w).hint_text("Write here").margin(8.0));
            let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui.add_enabled(ready, egui::Button::new("Send")).clicked() || enter {
                send = Some(c.input.clone());
                edit.request_focus();
            }
        });
        if let Some(t) = send {
            c.send(t);
        }
        true
    }
}

/// So a custom rod made in the chat shows its rules in Set up, where they can be fixed.
pub fn extras(ui: &mut egui::Ui, custom: &mut Custom) {
    let list = &mut custom.profile.extras;
    if list.is_empty() {
        return;
    }
    ui.strong("Special");
    let mut remove = None;
    for (i, e) in list.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            for q in &mut e.colors {
                ui.color_edit_button_srgb(q);
            }
            ui.add(egui::Slider::new(&mut e.tolerance, 0..=80).text("tolerance"));
            ui.label(format!("{}: {}", e.name, explain(e)));
            if ui.button("Remove").clicked() {
                remove = Some(i);
            }
        });
    }
    if let Some(i) = remove {
        list.remove(i);
    }
}
