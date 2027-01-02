//! The small window over Roblox while a new rod is learned, and the question whether to keep it.
use crate::{title, App, Game, DIM, TEXT};
use eframe::egui::{self, pos2, vec2, Color32, RichText, Sense, ViewportBuilder, ViewportCommand, ViewportId, WindowLevel};
use starlight::{auto::Auto, learn::{learn_as, Learned, Recording}, profile, win};
use std::{sync::{atomic::Ordering::Relaxed, mpsc::{channel, Receiver, TryRecvError}}, thread, time::Instant};

pub const TITLE: &str = "Starlight - new rod";
/// The longest recording, in seconds.
pub const LONGEST: u64 = 120;

pub enum Pop {
    /// The macro is fishing with a rod it doesn't know yet.
    Learning,
    Recording(Instant),
    Working(Receiver<(Recording, Result<Learned, String>)>),
    Made(Box<Learned>),
    Failed(String),
}

enum Do {
    Record,
    Finish,
    Cancel,
    Close,
    Stop,
    Again,
    Describe,
    Use,
    ByHand,
}

/// For looking at the screen.
pub fn example() -> Learned {
    let mut rod = profile::Profile { name: "Apollo's Sunshot".into(), bar_colors: (0..14).map(|i| [255, 120 + i * 9, 20 + i * 14]).collect(), ..Default::default() };
    rod.extras.push(profile::Extra { colors: vec![[250, 225, 20]], act: profile::Act::Press("E".into()), ..Default::default() });
    Learned { rod, notes: vec!["You pressed Q once. Do it at least twice in a recording if the rod needs it.".into()], sure: 0.97 }
}

impl App {
    pub fn record(&mut self, ctx: &egui::Context) {
        if !win::roblox_found() && !self.demo {
            self.message = "Roblox isn't open.".into();
            self.pop = None;
            return;
        }
        // The macro must be out of the way before the person takes over.
        self.shared.stop.store(true, Relaxed);
        self.shared.record_stop.store(false, Relaxed);
        self.pop = Some(Pop::Recording(Instant::now()));
        if self.demo {
            return;
        }
        let (s, ctx) = (self.shared.clone(), ctx.clone());
        let (builtin, name) = (self.builtin.clone(), self.new_name.clone());
        let names: Vec<String> = self.custom.iter().map(|c| &c.profile).chain(&self.builtin).map(|p| p.name.clone()).collect();
        let (tell, news) = channel();
        self.recorded = Some(news);
        thread::spawn(move || {
            let auto = Auto::new(builtin);
            let r = win::record(&auto, &names, &s.record_stop, LONGEST as f32);
            // The hotbar knows the name best.
            let name = r.name.clone().unwrap_or(name);
            starlight::wiki::look_up(&name);
            let made = if s.record_cancel.swap(false, Relaxed) { Err(String::new()) } else { if let Some(to) = starlight::learn::keep_at() { let _ = r.save(&to); } {
                // The answer usually takes a moment, and the recording can wait for it.
                for _ in 0..20 {
                    if starlight::wiki::known(&name).is_some() { break; }
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
                let facts = starlight::wiki::known(&name).unwrap_or_default();
                learn_as(&r, &auto, &name, facts.width()).map(|mut l| { l.notes.extend(facts.notes()); l })
            } };
            let _ = tell.send((r, made));
            ctx.request_repaint();
        });
    }

    /// Opens while the macro learns a rod, and when it's done.
    pub fn learned(&mut self, s: &starlight::engine::Status, running: bool) {
        if self.demo || self.game != Some(Game::Fisch) {
            return;
        }
        if let (true, Some(name), None) = (running && !self.shared.stop.load(Relaxed), &s.learning, &self.pop) {
            (self.new_name, self.pop) = (name.clone(), Some(Pop::Learning));
        }
        if !running && matches!(self.pop, Some(Pop::Learning)) {
            self.pop = None;
        }
        let made = if running { None } else { self.shared.status.lock().unwrap().made.take() };
        if let Some(made) = made {
            self.new_name = made.name.clone();
            self.recorded_pictures = made.pictures.clone();
            self.pop = Some(match &made.result {
                Ok(l) => Pop::Made(Box::new(l.clone())),
                Err(why) => Pop::Failed(why.clone()),
            });
        }
    }

    pub fn popup(&mut self, ctx: &egui::Context) {
        if let Some(Pop::Recording(since)) = self.pop {
            let over = self.shared.record_stop.load(Relaxed) || since.elapsed().as_secs() >= LONGEST;
            if over {
                self.pop = Some(match self.recorded.take() {
                    Some(news) => Pop::Working(news),
                    None => Pop::Failed("The recording got lost.".into()),
                });
            }
        }
        if let Some(Pop::Working(news)) = &self.pop {
            match news.try_recv() {
                Ok((r, made)) => {
                    self.recorded_pictures = r.pictures;
                    self.pop = Some(match made {
                        Ok(m) => Pop::Made(Box::new(m)),
                        Err(e) => Pop::Failed(e),
                    });
                }
                Err(TryRecvError::Disconnected) => self.pop = Some(Pop::Failed("Something went wrong while making it.".into())),
                Err(TryRecvError::Empty) => {}
            }
        }
        let Some(pop) = &self.pop else { return };
        let size = vec2(400.0, 204.0);
        let scale = ctx.pixels_per_point();
        let mut b = ViewportBuilder::default().with_title(TITLE).with_inner_size(size).with_resizable(false)
            .with_decorations(false).with_active(false).with_taskbar(false).with_window_level(WindowLevel::AlwaysOnTop);
        // At the top of the game, clear of the reel, the hotbar and the shake button.
        if let (None, Some((x, y, w, _))) = (self.pop_at, win::window()) {
            self.pop_at = Some(pos2((x as f32 + w as f32 / 2.0) / scale - size.x / 2.0, y as f32 / scale + 12.0));
        }
        if let Some(at) = self.pop_at {
            b = b.with_position(at);
        }
        let name = self.new_name.clone();
        let phase = self.shared.status.lock().unwrap().phase;
        let warn = Color32::from_rgb(255, 215, 120);
        let act = ctx.show_viewport_immediate(ViewportId::from_hash_of("new rod"), b, |ctx, _| {
            // Clicking it must not take the keyboard from Roblox.
            win::stay_behind(TITLE, true);
            let mut act = None;
            let frame = egui::Frame::NONE.fill(Color32::from_rgb(18, 17, 34)).inner_margin(14.0);
            egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
                let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
                if ui.interact(bar, ui.id().with("drag"), Sense::drag()).drag_started() {
                    ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                }
                let head = |ui: &egui::Ui, text: String| {
                    ui.painter().text(bar.left_center(), egui::Align2::LEFT_CENTER, text, title(16.0), Color32::WHITE);
                };
                let mut buttons = |ui: &mut egui::Ui, list: Vec<(&str, Do)>| {
                    ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                        ui.horizontal(|ui| {
                            for (i, (text, what)) in list.into_iter().enumerate() {
                                let mut b = egui::Button::new(RichText::new(text).color(Color32::WHITE)).min_size(vec2(0.0, 30.0));
                                if i == 0 {
                                    b = b.fill(Color32::from_rgb(104, 84, 205));
                                }
                                if ui.add(b).clicked() {
                                    act = Some(what);
                                }
                            }
                        });
                    });
                };
                match pop {
                    Pop::Learning => {
                        head(ui, format!("New rod: {name}"));
                        ui.label(RichText::new("I'm fishing with it to learn its bar. Hands off the mouse until I ask you about it. The first fish may get away.").color(TEXT));
                        ui.horizontal(|ui| {
                            ui.spinner();
                            let (_, now) = phase.split_once(": ").unwrap_or(("", if phase.is_empty() { "starting" } else { phase }));
                            ui.label(RichText::new(format!("Now: {now}")).color(warn));
                        });
                        if let Some(n) = starlight::wiki::known(&name).and_then(|f| f.notes().into_iter().next()) {
                            ui.label(RichText::new(format!("The wiki knows it. {n}")).color(DIM));
                        }
                        buttons(ui, vec![("Stop (F6)", Do::Stop)]);
                    }
                    Pop::Recording(since) => {
                        let s = since.elapsed().as_secs();
                        head(ui, format!("Recording {}:{:02}", s / 60, s % 60));
                        ui.label(RichText::new("Catch one or two fish yourself, the way you always do. If the rod needs a key or a click, do it at least twice.").color(TEXT));
                        ui.label(RichText::new("Press F7 when you're done.").color(warn));
                        buttons(ui, vec![("Done (F7)", Do::Finish), ("Cancel", Do::Cancel)]);
                    }
                    Pop::Working(_) => {
                        head(ui, "Making your rod...".into());
                        ui.horizontal(|ui| { ui.spinner(); ui.label(RichText::new("This takes a few seconds.").color(DIM)); });
                    }
                    Pop::Made(m) => {
                        head(ui, format!("Create {}?", m.rod.name));
                        ui.horizontal(|ui| {
                            for (text, colors) in [("Bar", &m.rod.bar_colors), ("Fish", &m.rod.fish_colors)] {
                                ui.label(RichText::new(text).color(DIM));
                                for q in colors.iter().step_by(colors.len() / 8 + 1) {
                                    let (r, _) = ui.allocate_exact_size(vec2(12.0, 14.0), Sense::hover());
                                    ui.painter().rect_filled(r, 2.0, Color32::from_rgb(q[0], q[1], q[2]));
                                }
                            }
                        });
                        egui::ScrollArea::vertical().max_height(52.0).show(ui, |ui| {
                            let looks = m.rod.shape.as_ref().map_or(1, |s| s.looks.len());
                            let states = if looks > 1 { " It also knows the bar after it changes color." } else { "" };
                            ui.label(RichText::new(format!("Saw the bar and the fish {:.0}% of the time.{states}", m.sure * 100.0)).color(TEXT));
                            for e in &m.rod.extras {
                                ui.label(RichText::new(format!("{}.", starlight::designer::explain(e))).color(TEXT));
                            }
                            for n in &m.notes {
                                ui.label(RichText::new(n).color(warn));
                            }
                        });
                        buttons(ui, vec![("Create it", Do::Use), ("Try again", Do::Again), ("No", Do::Close)]);
                    }
                    Pop::Failed(why) => {
                        head(ui, "That didn't work".into());
                        ui.label(RichText::new(format!("{why} Keep this window off the bar. You can also catch a fish yourself while I watch.")).color(TEXT));
                        buttons(ui, vec![("Try again", Do::Again), ("I'll fish", Do::Record), ("Describe it", Do::Describe), ("By hand", Do::ByHand), ("No", Do::Close)]);
                    }
                }
            });
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
            act
        });
        match act {
            None => {}
            Some(Do::Record) => self.record(ctx),
            Some(Do::Finish) => self.shared.record_stop.store(true, Relaxed),
            Some(Do::Cancel) => {
                self.shared.record_cancel.store(true, Relaxed);
                self.shared.record_stop.store(true, Relaxed);
                (self.pop, self.recorded, self.dismissed) = (None, None, true);
            }
            Some(Do::Close) => (self.pop, self.dismissed) = (None, true),
            Some(Do::Stop) => (self.pop, self.dismissed) = { self.shared.stop.store(true, Relaxed); (None, true) },
            Some(Do::Again) => {
                self.pop = None;
                self.start_with(Some(name));
            }
            Some(Do::Describe) => {
                self.pop = None;
                self.design(name);
                self.game = Some(Game::Fisch);
                ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(ViewportCommand::Focus);
            }
            Some(Do::Use) => if let Some(Pop::Made(m)) = self.pop.take() {
                self.keep(m.rod);
                if self.message.is_empty() {
                    self.start();
                }
            },
            Some(Do::ByHand) => {
                self.pop = None;
                self.dismissed = true;
                self.add_custom(profile::Profile { name, ..Default::default() });
                self.frames = std::mem::take(&mut self.recorded_pictures);
                (self.frame, self.uploaded) = (self.frames.len() / 2, None);
                self.settings.minimal = false;
                ctx.send_viewport_cmd(ViewportCommand::Focus);
            }
        }
    }

    /// Saves a made rod, in place of an older one with the same name.
    fn keep(&mut self, rod: profile::Profile) {
        match starlight::hotbar::same_rod(&rod.name, self.custom.iter().map(|c| c.profile.name.as_str())).or(self.custom.iter().position(|c| c.profile.name == rod.name)) {
            Some(i) => {
                self.custom[i].profile = rod;
                self.select(crate::Sel::Custom(i));
            }
            None => self.add_custom(rod),
        }
        self.setup = false;
        self.message.clear();
        if let crate::Sel::Custom(i) = self.sel {
            if let Err(e) = profile::save_custom(&mut self.custom[i]) {
                self.message = format!("Couldn't save: {e}");
            }
        }
        self.save_settings();
    }
}
