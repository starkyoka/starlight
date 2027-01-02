#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod chat;
mod popup;
mod sky;

use eframe::egui::{
    self, pos2, vec2, Align2, Color32, ColorImage, FontId, Id, Pos2, Rect, RichText, Sense, Stroke, StrokeKind,
    TextureHandle, TextureOptions, Vec2, ViewportCommand,
};
use sky::{fade, mix};
use starlight::{
    engine::{Engine, Macro, Status},
    profile::{self, BarMode, Custom, Profile, ReelStyle, Region, Rgb, Settings, ShakeMode, StrikeKey},
    rell::{Activity, Rell, TakeOut},
    special::MELODIES,
    vision::{detect, Detection, Frame},
    win,
};
use std::{
    sync::{atomic::{AtomicBool, Ordering::Relaxed}, Arc, Mutex},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const F6: u16 = 0x75;
const F7: u16 = 0x76;
/// The part of the window saved for calibration, and how many snapshots.
const SNAP: Region = [0.0, 0.6, 1.0, 1.0];
const SNAP_COUNT: usize = 48;
const TEXT: Color32 = Color32::from_rgb(232, 235, 255);
const DIM: Color32 = Color32::from_rgb(150, 155, 190);
/// Everything in the main panel starts this far from its edge.
const MARGIN: f32 = 28.0;
const FULL: Vec2 = vec2(1080.0, 700.0);
const SMALL: Vec2 = vec2(330.0, 190.0);

#[derive(Default)]
struct Shared {
    stop: AtomicBool,
    running: AtomicBool,
    want_start: AtomicBool,
    want_capture: AtomicBool,
    capturing: AtomicBool,
    record_stop: AtomicBool,
    record_cancel: AtomicBool,
    status: Mutex<Status>,
    captured: Mutex<Option<Vec<Frame>>>,
}

#[derive(Clone, Copy, PartialEq)]
enum Pick {
    Bar,
    Fish,
    Track,
}

#[derive(Clone, Copy, PartialEq, Hash)]
enum Sel {
    Builtin(usize),
    Custom(usize),
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Game {
    Fisch,
    RellSeas,
}

/// The launch menu. Another game needs a line here, a picture, and its screen.
const GAMES: [(Game, &str, &str, [u8; 3]); 2] = [
    (Game::Fisch, "Fisch", "18 rods built in, and it learns new ones", [150, 130, 255]),
    (Game::RellSeas, "RELL Seas", "5 early macros, made from the trailers", [70, 165, 235]),
];

struct Task {
    what: Activity,
    name: &'static str,
    accent: [u8; 3],
    does: &'static str,
    ready: &'static str,
}

const TASKS: [Task; 5] = [
    Task { what: Activity::Fishing, name: "Fishing", accent: [70, 180, 255], does: "Casts at full power, tilts with A and D, and stops reeling on red.", ready: "Equip your fishing rod and face the water." },
    Task { what: Activity::Cooking, name: "Cooking", accent: [255, 165, 75], does: "Watches the gauge and takes the food out when it's green.", ready: "Start cooking, then leave your cursor on the food." },
    Task { what: Activity::Lockpick, name: "Lockpicking", accent: [240, 205, 110], does: "Works out the order of the five pins.", ready: "Press start, then open the lock." },
    Task { what: Activity::Slicer, name: "Chef Slicer", accent: [255, 110, 130], does: "Swings the blade across everything that flies up.", ready: "Open Chef Slicer in the kitchen, then press F6." },
    Task { what: Activity::Gather, name: "Chop, mine and dig", accent: [125, 220, 145], does: "Keeps swinging your tool.", ready: "Equip your tool and face a tree, rock or dig spot." },
];

struct App {
    /// None is the menu.
    game: Option<Game>,
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
    builtin: Vec<Profile>,
    custom: Vec<Custom>,
    settings: Settings,
    sel: Sel,
    /// The rod list from top to bottom.
    order: Vec<Sel>,
    /// The rod being dragged, and how far below its top edge it was grabbed.
    lifted: Option<(Sel, f32)>,
    setup: bool,
    message: String,
    frames: Vec<Frame>,
    frame: usize,
    uploaded: Option<usize>,
    pick: Pick,
    drag: Option<Pos2>,
    confirm_delete: bool,
    snap_tex: Option<TextureHandle>,
    born: Instant,
    accent: [f32; 3],
    /// Smoothed bar left, bar right, fish, and how visible the reel is.
    reel: [f32; 4],
    started: Option<Instant>,
    elapsed: Duration,
    /// Feeds made-up readings to the display. Sends no input.
    demo: bool,
    painted: u32,
    /// The rod designer, while it's open.
    chat: Option<chat::Chat>,
    /// Chatbots that are still shutting down.
    leaving: Vec<JoinHandle<()>>,
    /// Which window size was asked for last.
    small: bool,
    /// The window over the game for a new rod, the rod's name, and where it is.
    pop: Option<popup::Pop>,
    new_name: String,
    pop_at: Option<Pos2>,
    recorded: Option<std::sync::mpsc::Receiver<(starlight::learn::Recording, Result<starlight::learn::Learned, String>)>>,
    recorded_pictures: Vec<Frame>,
    /// The person said not now, until the next start.
    dismissed: bool,
}

fn image(f: &Frame) -> ColorImage {
    let rgba: Vec<u8> = f.data.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], 255]).collect();
    ColorImage::from_rgba_unmultiplied([f.w, f.h], &rgba)
}

fn upload(ctx: &egui::Context, slot: &mut Option<TextureHandle>, name: &str, f: &Frame) {
    match slot {
        Some(t) => t.set(image(f), TextureOptions::NEAREST),
        None => *slot = Some(ctx.load_texture(name, image(f), TextureOptions::NEAREST)),
    }
}

fn overlay(ui: &egui::Ui, r: Rect, d: Detection) {
    let x = |v: f32| r.left() + v * r.width();
    if let Some((a, b)) = d.bar {
        let bar = Rect::from_x_y_ranges(x(a)..=x(b), r.y_range());
        ui.painter().rect_stroke(bar, 0.0, Stroke::new(2.0_f32, Color32::LIGHT_GREEN), StrokeKind::Inside);
    }
    if let Some(f) = d.fish {
        ui.painter().vline(x(f), r.y_range(), Stroke::new(2.0_f32, Color32::RED));
    }
}

fn style(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let root = std::env::var("SystemRoot").unwrap_or("C:\\Windows".into());
    for (name, file) in [("body", "segoeui.ttf"), ("title", "seguisb.ttf")] {
        let family = if name == "body" { egui::FontFamily::Proportional } else { egui::FontFamily::Name("title".into()) };
        let mut list = fonts.families[&egui::FontFamily::Proportional].clone();
        if let Ok(bytes) = std::fs::read(format!("{root}\\Fonts\\{file}")) {
            fonts.font_data.insert(name.into(), Arc::new(egui::FontData::from_owned(bytes)));
            list.insert(0, name.into());
        }
        fonts.families.insert(family, list);
    }
    ctx.set_fonts(fonts);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = vec2(8.0, 8.0);
        s.spacing.button_padding = vec2(12.0, 6.0);
        s.spacing.interact_size.y = 30.0;
        s.interaction.selectable_labels = false;
        let v = &mut s.visuals;
        *v = egui::Visuals::dark();
        v.override_text_color = Some(TEXT);
        v.extreme_bg_color = Color32::from_rgba_unmultiplied(6, 6, 18, 200);
        for (w, a) in [(&mut v.widgets.inactive, 20), (&mut v.widgets.hovered, 42), (&mut v.widgets.active, 62), (&mut v.widgets.open, 42)] {
            w.weak_bg_fill = Color32::from_rgba_unmultiplied(190, 180, 255, a);
            w.bg_fill = w.weak_bg_fill;
            w.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(190, 180, 255, a));
            w.corner_radius = 9.into();
        }
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(190, 180, 255, 22));
    });
}

fn title(size: f32) -> FontId {
    FontId::new(size, egui::FontFamily::Name("title".into()))
}

/// A layered surface: darker than the sky, lit from its top edge, no outline.
fn panel(p: &egui::Painter, r: Rect, accent: Color32) {
    p.rect_filled(r, 16.0, Color32::from_rgba_unmultiplied(9, 9, 25, 185));
    sky::glow(&p.with_clip_rect(r), r.center_top() + vec2(0.0, 6.0), vec2(r.width() * 0.48, 120.0), accent, 0.07);
}

/// Text with every digit in a cell of the same width, so counters don't jitter.
fn figures(p: &egui::Painter, c: Pos2, text: &str) {
    let font = title(20.0);
    let width = |ch: char| p.layout_no_wrap(ch.into(), font.clone(), Color32::WHITE).size().x;
    let digit = ('0'..='9').map(width).fold(0.0, f32::max);
    let cells: Vec<_> = text.chars().map(|ch| (ch, if ch.is_ascii_digit() { digit } else { width(ch) })).collect();
    let mut x = c.x - cells.iter().map(|c| c.1).sum::<f32>() / 2.0;
    for (ch, w) in cells {
        p.text(pos2(x + w / 2.0, c.y), Align2::CENTER_CENTER, ch, font.clone(), Color32::WHITE);
        x += w;
    }
}

/// A labelled switch. Returns true when it's clicked.
fn switch(ui: &egui::Ui, r: Rect, name: &str, on: bool, enabled: bool, accent: Color32, tip: &str) -> bool {
    let resp = ui.interact(r, Id::new(("switch", name)), if enabled { Sense::click() } else { Sense::hover() });
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, enabled, on, name));
    let k = ui.ctx().animate_bool(resp.id, on);
    let h = (enabled && (resp.hovered() || resp.has_focus())) as u8;
    let dim = if enabled { 1.0 } else { 0.55 };
    let p = ui.painter();
    p.rect_filled(r, 10.0, Color32::from_rgba_unmultiplied(190, 185, 255, 14 + 18 * h));
    let t = Rect::from_min_size(pos2(r.left() + 10.0, r.center().y - 8.0), vec2(28.0, 16.0));
    p.rect_filled(t, 8.0, fade(mix(Color32::from_rgb(52, 50, 84), accent, k), dim));
    p.circle_filled(pos2(t.left() + 8.0 + 12.0 * k, t.center().y), 5.5, fade(Color32::WHITE, dim));
    p.text(pos2(t.right() + 9.0, r.center().y), Align2::LEFT_CENTER, name, title(13.5), fade(TEXT, dim));
    let clicked = resp.clicked();
    resp.on_hover_text(tip);
    clicked
}

/// How a rod is remembered in the saved order.
fn rod_key(builtin: &[Profile], custom: &[Custom], s: Sel) -> String {
    match s {
        Sel::Builtin(i) => builtin[i].name.clone(),
        Sel::Custom(i) => custom[i].path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into()).unwrap_or_default(),
    }
}

/// One row of a list: a star in its own color, and an aura when chosen.
/// Returns how hovered it is.
#[allow(clippy::too_many_arguments)]
fn card(ui: &egui::Ui, r: Rect, resp: &egui::Response, name: &str, accent: [u8; 3], on: bool, free: bool, lift: f32, t: f32) -> f32 {
        let on = ui.ctx().animate_bool_with_time(resp.id.with("on"), on, 0.25);
        // Tab and the arrow keys look the same as the mouse.
        let over = free && (resp.hovered() || resp.has_focus());
        let hover = ui.ctx().animate_bool_with_time(resp.id.with("hover"), over, 0.15).max(lift);
        let accent = Color32::from_rgb(accent[0], accent[1], accent[2]);
        let q = r.shrink2(vec2(4.0, 2.0)).expand(lift * 2.0);
        let paint = ui.painter();
        if lift > 0.0 {
            sky::glow(paint, q.center() + vec2(0.0, 6.0), vec2(q.width() * 0.6, 44.0), accent, 0.35 * lift);
            paint.rect_filled(q, 12.0, fade(Color32::from_rgb(24, 22, 50), 0.96 * lift));
        }
        paint.rect_filled(q, 12.0, Color32::from_rgba_unmultiplied(190, 185, 255, (5.0 + hover * 17.0) as u8));
        if on > 0.0 {
            // Only the chosen rod gets color, a border and an aura.
            let (side, clear) = (fade(accent, 0.34 * on), fade(accent, 0.03));
            sky::gradient(&paint.with_clip_rect(q.shrink(2.0)), q, [side, clear, clear, side]);
            paint.rect_stroke(q, 12.0, Stroke::new(1.3_f32, fade(accent, 0.8 * on)), StrokeKind::Inside);
        }
        let c = pos2(q.left() + 24.0, q.center().y);
        sky::glow(paint, c, Vec2::splat(15.0 + 9.0 * on), accent, 0.30 + 0.45 * on);
        let turn = hover * (0.785 + t * 0.7);
        let ink = mix(accent, Color32::WHITE, 0.25 + 0.45 * on);
        sky::spark(paint, c, 10.0 + 2.0 * on, turn, 0.37, ink);
        paint.circle_filled(c, 2.4 + 0.5 * on, mix(accent, Color32::WHITE, 0.85));
        paint.text(pos2(q.left() + 46.0, c.y), Align2::LEFT_CENTER, name, FontId::proportional(14.5), mix(Color32::from_rgb(190, 194, 224), Color32::WHITE, on.max(hover * 0.6)));
        hover
}

impl App {
    /// Switches screens. The new one fades in.
    fn open(&mut self, ctx: &egui::Context, game: Option<Game>) {
        self.game = game;
        self.message.clear();
        (self.started, self.elapsed) = (None, Duration::ZERO);
        *self.shared.status.lock().unwrap() = Status::default();
        ctx.animate_bool_with_time(Id::new("screen"), false, 0.0);
    }

    fn task(&self) -> &'static Task {
        TASKS.iter().find(|k| k.what == self.settings.activity).unwrap_or(&TASKS[0])
    }

    fn menu(&mut self, ui: &mut egui::Ui, full: Rect, t: f32) {
        let p = ui.painter().clone();
        p.text(pos2(full.center().x, full.top() + 104.0), Align2::CENTER_CENTER, "What are you playing?", title(32.0), Color32::WHITE);
        let size = vec2(400.0, 430.0);
        let gap = 36.0;
        let left = full.center().x - (size.x * GAMES.len() as f32 + gap * (GAMES.len() - 1) as f32) / 2.0;
        for (i, &(game, name, about, c)) in GAMES.iter().enumerate() {
            let r = Rect::from_min_size(pos2(left + i as f32 * (size.x + gap), full.top() + 168.0), size);
            let resp = ui.interact(r, Id::new(("game", i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name));
            let lift = ui.ctx().animate_bool_with_time(resp.id, resp.hovered() || resp.has_focus(), 0.2);
            let accent = Color32::from_rgb(c[0], c[1], c[2]);
            let r = r.translate(vec2(0.0, -8.0 * lift));
            sky::glow(&p, r.center() + vec2(0.0, 30.0), r.size() * 0.78, accent, 0.12 + 0.20 * lift);
            p.rect_filled(r, 20.0, mix(Color32::from_rgb(13, 12, 34), accent, 0.10));
            match game {
                Game::Fisch => sky::lake(&p, r, t, accent, lift),
                Game::RellSeas => sky::voyage(&p, r, t, accent, lift),
            }
            p.rect_stroke(r, 20.0, Stroke::new(1.3 + lift, fade(mix(accent, Color32::WHITE, 0.25 * lift), 0.45 + 0.5 * lift)), StrokeKind::Inside);
            p.text(r.left_bottom() + vec2(28.0, -70.0), Align2::LEFT_CENTER, name, title(30.0), Color32::WHITE);
            p.text(r.left_bottom() + vec2(28.0, -36.0), Align2::LEFT_CENTER, about, FontId::proportional(15.0), TEXT);
            if game == Game::RellSeas {
                let g = p.layout_no_wrap("Not out yet".into(), title(13.0), Color32::WHITE);
                let tag = Rect::from_min_size(r.min + vec2(20.0, 20.0), g.size() + vec2(24.0, 12.0));
                p.rect_filled(tag, 10.0, Color32::from_rgba_unmultiplied(8, 8, 26, 190));
                p.galley(tag.min + vec2(12.0, 6.0), g, Color32::WHITE);
            }
            if resp.clicked() {
                self.open(ui.ctx(), Some(game));
            }
        }
    }

    fn tasks(&mut self, ui: &mut egui::Ui, running: bool, t: f32) {
        ui.add_space(4.0);
        ui.label(RichText::new("  MACROS").font(title(11.5)).color(DIM));
        ui.spacing_mut().item_spacing.y = 0.0;
        for k in &TASKS {
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::click());
            card(ui, r, &resp, k.name, k.accent, self.settings.activity == k.what, true, 0.0, t);
            if resp.clicked() && !running {
                self.settings.activity = k.what;
                self.message.clear();
                *self.shared.status.lock().unwrap() = Status::default();
                self.save_settings();
            }
        }
    }

    fn rell_tab(&mut self, ui: &mut egui::Ui, r: Rect, s: &Status, running: bool, t: f32, accent: Color32) {
        let k = self.task();
        let ticks = (k.what == Activity::Lockpick).then(|| s.ticks.unwrap_or((0, 5)));
        self.controls(ui, r, s, running, t, accent, ticks);
        let n = |v: u32| v.to_string();
        let stats = match k.what {
            Activity::Fishing => vec![("CAUGHT", n(s.reels)), ("CASTS", n(s.casts))],
            Activity::Cooking => vec![("DISHES", n(s.reels))],
            Activity::Lockpick => vec![("LOCKS", n(s.reels)), ("CLICKS", n(s.clicks))],
            Activity::Slicer => vec![],
            Activity::Gather => vec![("SWINGS", n(s.clicks))],
        };
        let bar = matches!(k.what, Activity::Fishing | Activity::Cooking);
        let track = self.readout(ui, r, t, accent, bar, stats);
        let p = ui.painter().clone();
        let x = track.left();
        p.text(pos2(x, r.top() + 458.0), Align2::LEFT_CENTER, k.does, title(15.0), TEXT);
        p.text(pos2(x, r.top() + 484.0), Align2::LEFT_CENTER, k.ready, FontId::proportional(14.0), DIM);
        let note = "RELL Seas isn't out yet. This was made from its trailers, so it may need fixing on release day.";
        p.text(pos2(x, r.top() + 510.0), Align2::LEFT_CENTER, note, FontId::proportional(14.0), Color32::from_rgb(255, 215, 120));
        if k.what == Activity::Cooking {
            let at = Rect::from_min_size(pos2(track.right() - 210.0, r.top() + 443.0), vec2(210.0, 32.0));
            let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(at).layout(egui::Layout::right_to_left(egui::Align::Center)));
            let before = self.settings.take_out;
            ui.add_enabled_ui(!running, |ui| {
                ui.selectable_value(&mut self.settings.take_out, TakeOut::Z, "Z key");
                ui.selectable_value(&mut self.settings.take_out, TakeOut::Click, "Click");
                ui.label("Take out with");
            });
            if before != self.settings.take_out {
                self.save_settings();
            }
        }
    }

    fn new(ctx: &egui::Context, demo: bool) -> Self {
        style(ctx);
        let shared = Arc::new(Shared::default());
        let (s, ctx) = (shared.clone(), ctx.clone());
        // Own thread, so F6 stops the macro even if the window is minimized.
        thread::spawn(move || {
            let mut was = [false; 2];
            loop {
                let is = [win::key_down(F6), win::key_down(F7)];
                if is[0] && !was[0] {
                    if s.running.load(Relaxed) { s.stop.store(true, Relaxed) } else { s.want_start.store(true, Relaxed) }
                    ctx.request_repaint();
                }
                if is[1] && !was[1] {
                    s.want_capture.store(true, Relaxed);
                    ctx.request_repaint();
                }
                was = is;
                thread::sleep(Duration::from_millis(15));
            }
        });
        let (custom, errors) = profile::load_custom();
        let (builtin, settings) = (profile::builtin(), Settings::load());
        let sel = builtin.iter().position(|p| p.name == settings.rod).map(Sel::Builtin)
            .or(custom.iter().position(|c| c.profile.name == settings.rod).map(Sel::Custom))
            .unwrap_or(Sel::Builtin(0));
        let mut order: Vec<Sel> = (0..builtin.len()).map(Sel::Builtin).chain((0..custom.len()).map(Sel::Custom)).collect();
        // Rods the saved order doesn't know yet go to the end.
        order.sort_by_key(|&s| settings.order.iter().position(|k| *k == rod_key(&builtin, &custom, s)).unwrap_or(usize::MAX));
        App {
            game: None, shared, worker: None, builtin, custom, settings, sel, order, lifted: None, setup: false,
            message: errors.join("\n"), frames: vec![], frame: 0, uploaded: None, pick: Pick::Bar, drag: None,
            confirm_delete: false, snap_tex: None, born: Instant::now(), accent: [160.0, 170.0, 255.0],
            reel: [0.3, 0.7, 0.5, 0.0], started: None, elapsed: Duration::ZERO, demo, painted: 0, chat: None, leaving: vec![], small: false,
            pop: None, new_name: String::new(), pop_at: None, recorded: None, recorded_pictures: vec![], dismissed: false,
        }
    }

    fn profile(&self) -> &Profile {
        self.rod(self.sel)
    }

    fn rod(&self, s: Sel) -> &Profile {
        match s {
            Sel::Builtin(i) => &self.builtin[i],
            Sel::Custom(i) => &self.custom[i].profile,
        }
    }

    fn save_settings(&mut self) {
        if self.demo {
            return;
        }
        self.settings.rod = self.profile().name.clone();
        self.settings.order = self.order.iter().map(|&s| rod_key(&self.builtin, &self.custom, s)).collect();
        if let Err(e) = self.settings.save() {
            self.message = format!("Couldn't save settings: {e}");
        }
    }

    fn start(&mut self) {
        self.start_with(None);
    }

    /// `learn` makes a macro for the rod in hand, and is its name if that can't be read.
    fn start_with(&mut self, learn: Option<String>) {
        if matches!(self.pop, Some(popup::Pop::Recording(_) | popup::Pop::Working(_))) {
            return;
        }
        if self.demo || self.game.is_none() || self.shared.running.load(Relaxed) || self.shared.capturing.load(Relaxed) {
            return;
        }
        if !win::roblox_found() {
            self.message = "Roblox isn't open.".into();
            return;
        }
        self.message.clear();
        (self.pop, self.pop_at, self.dismissed) = (None, None, false);
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
        *self.shared.status.lock().unwrap() = Status::default();
        self.shared.stop.store(false, Relaxed);
        self.shared.running.store(true, Relaxed);
        self.started = Some(Instant::now());
        let mut profile = self.profile().clone();
        (profile.strike_key, profile.melody) = (self.settings.strike_key, self.settings.melody);
        let (game, activity, take_out) = (self.game, self.settings.activity, self.settings.take_out);
        let auto = self.settings.auto.then(|| (self.builtin.clone(), self.custom.iter().map(|c| c.profile.clone()).collect()));
        let ignored = self.settings.ignored.clone();
        let s = self.shared.clone();
        if auto.is_some() && game == Some(Game::Fisch) {
            starlight::wiki::refresh_names();
        }
        self.worker = Some(thread::spawn(move || {
            let io = win::WinIo::new();
            if game == Some(Game::RellSeas) {
                Rell { io, activity, take_out, stop: &s.stop, status: &s.status }.run();
            } else {
                let mut engine = Engine::new(io, profile, &s.stop, &s.status);
                match (auto, learn) {
                    (Some(rods), Some(name)) => engine.with_auto(rods.0, rods.1).learning(name).run(),
                    (Some(rods), None) => engine.with_auto(rods.0, rods.1).ignoring(ignored).run(),
                    _ => engine.run(),
                }
            }
            s.running.store(false, Relaxed);
        }));
    }

    fn capture(&mut self) {
        if self.shared.running.load(Relaxed) || self.shared.capturing.swap(true, Relaxed) {
            return;
        }
        self.message = "Capturing 12 seconds: reel in a fish by hand now.".into();
        let s = self.shared.clone();
        thread::spawn(move || {
            let mut frames = vec![];
            for _ in 0..SNAP_COUNT {
                frames.extend(win::grab(SNAP));
                thread::sleep(Duration::from_millis(250));
            }
            *s.captured.lock().unwrap() = Some(frames);
            s.capturing.store(false, Relaxed);
        });
    }

    fn select(&mut self, sel: Sel) {
        if let Some(c) = self.chat.take() {
            self.leaving.extend(c.close());
        }
        if self.sel != sel {
            self.sel = sel;
            self.confirm_delete = false;
            self.message.clear();
            self.save_settings();
        }
    }

    /// The minimal window: no sky, no glow, just what's needed.
    fn compact(&mut self, ui: &mut egui::Ui, full: Rect, s: &Status, running: bool) {
        ui.painter().rect_filled(full, 0.0, Color32::from_rgb(18, 18, 24));
        // Only the top edge. A drag that began on a button would eat the click.
        let top = Rect::from_min_max(full.min, pos2(full.right() - 150.0, full.top() + 34.0));
        if ui.interact(top, Id::new("drag-small"), Sense::drag()).drag_started() {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(full.shrink(12.0)));
        let fisch = self.game == Some(Game::Fisch);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Starlight").font(title(15.0)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("×").on_hover_text("Close").clicked() {
                    ui.ctx().send_viewport_cmd(ViewportCommand::Close);
                }
                if ui.small_button("–").on_hover_text("Minimize").clicked() {
                    ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true));
                }
                if ui.small_button("Full view").clicked() {
                    self.settings.minimal = false;
                    self.save_settings();
                }
            });
        });
        ui.add_enabled_ui(!running, |ui| ui.horizontal(|ui| {
            if !fisch {
                ui.label(self.task().name);
                return;
            }
            let mut pick = None;
            egui::ComboBox::from_id_salt("rod").width(170.0).selected_text(&self.profile().name).show_ui(ui, |ui| {
                for &sel in &self.order {
                    if ui.selectable_label(sel == self.sel, &self.rod(sel).name).clicked() {
                        pick = Some(sel);
                    }
                }
            });
            if let Some(sel) = pick {
                self.select(sel);
            }
            if ui.checkbox(&mut self.settings.auto, "Auto Rod").changed() {
                self.save_settings();
            }
        }));
        let text = RichText::new(if running { "Stop (F6)" } else { "Start (F6)" }).font(title(15.0));
        if ui.add_sized(vec2(ui.available_width(), 36.0), egui::Button::new(text)).clicked() {
            if running { self.shared.stop.store(true, Relaxed) } else { self.start() }
        }
        let warn = Color32::from_rgb(255, 215, 120);
        if let Some(name) = self.stranger(s) {
            if ui.link(RichText::new(format!("\"{name}\" is new. Learn this rod?")).color(warn)).clicked() {
                self.start();
            }
        } else if !self.message.is_empty() {
            ui.label(RichText::new(&self.message).color(warn));
        } else {
            let secs = self.elapsed.as_secs();
            let phase = if s.phase.is_empty() || !running { "Ready" } else { s.phase };
            ui.label(RichText::new(format!("{phase}  ·  {} reels  ·  {}:{:02}:{:02}", s.reels, secs / 3600, secs / 60 % 60, secs % 60)).color(DIM));
        }
    }

    fn title_bar(&mut self, ui: &mut egui::Ui, r: Rect, t: f32, accent: Color32, running: bool) {
        let drag = ui.interact(r, Id::new("drag"), Sense::click_and_drag());
        if drag.drag_started() {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }
        let p = ui.painter();
        let c = pos2(r.left() + 30.0, r.center().y);
        sky::glow(p, c, Vec2::splat(26.0), accent, 0.5);
        sky::star(p, c, 12.0 + (t * 2.0).sin(), t * 0.4, Color32::WHITE);
        // Letters shimmer one after another.
        let mut x = c.x + 22.0;
        for (i, ch) in "STARLIGHT".chars().enumerate() {
            let k = ((t * 1.5 - i as f32 * 0.35).sin() * 0.5 + 0.5).powi(4);
            let q = p.text(pos2(x, c.y), Align2::LEFT_CENTER, ch, title(19.0), mix(TEXT, accent, k));
            x = q.right() + 4.0;
        }
        if self.game.is_some() {
            let b = Rect::from_min_size(pos2(x + 18.0, c.y - 15.0), vec2(118.0, 30.0));
            let resp = ui.interact(b, Id::new("games"), if running { Sense::hover() } else { Sense::click() });
            let h = ui.ctx().animate_bool(resp.id, !running && (resp.hovered() || resp.has_focus()));
            let ink = fade(mix(TEXT, Color32::WHITE, h), if running { 0.4 } else { 1.0 });
            ui.painter().rect_filled(b, 10.0, Color32::from_rgba_unmultiplied(190, 185, 255, (14.0 + 24.0 * h) as u8));
            let a = pos2(b.left() + 17.0 - 2.0 * h, b.center().y);
            ui.painter().line(vec![a + vec2(4.0, -5.0), a + vec2(-1.0, 0.0), a + vec2(4.0, 5.0)], Stroke::new(1.8_f32, ink));
            ui.painter().text(pos2(b.left() + 31.0, b.center().y), Align2::LEFT_CENTER, "All games", title(13.5), ink);
            if resp.clicked() {
                self.open(ui.ctx(), None);
            }
            if running {
                resp.on_hover_text("Stop first to switch games.");
            }
            let mut x = b.right() + 14.0;
            if self.game == Some(Game::Fisch) {
                let r = Rect::from_min_size(pos2(x, c.y - 15.0), vec2(124.0, 30.0));
                let tip = "Reads the rod's name in your hotbar before every cast, and waits while your equipment bag is open. Lullaby works in any mode.";
                if switch(ui, r, "Auto Rod", self.settings.auto, !running, accent, tip) {
                    self.settings.auto = !self.settings.auto;
                    self.save_settings();
                }
                x = r.right() + 10.0;
            }
            let r = Rect::from_min_size(pos2(x, c.y - 15.0), vec2(116.0, 30.0));
            if switch(ui, r, "Minimal", self.settings.minimal, true, accent, "A small, plain window.") {
                self.settings.minimal = true;
                self.save_settings();
            }
        }
        for (i, name) in ["close", "min"].into_iter().enumerate() {
            let b = Rect::from_center_size(pos2(r.right() - 26.0 - i as f32 * 36.0, r.center().y), Vec2::splat(28.0));
            let resp = ui.interact(b, Id::new(name), Sense::click());
            let h = ui.ctx().animate_bool(resp.id, resp.hovered());
            let red = Color32::from_rgb(255, 80, 100);
            ui.painter().circle_filled(b.center(), 13.0, fade(if i == 0 { red } else { accent }, 0.08 + 0.5 * h));
            let s = Stroke::new(1.6_f32, mix(DIM, Color32::WHITE, h));
            let (c, d) = (b.center(), 4.0);
            if i == 0 {
                ui.painter().line_segment([c - Vec2::splat(d), c + Vec2::splat(d)], s);
                ui.painter().line_segment([c + vec2(d, -d), c + vec2(-d, d)], s);
            } else {
                ui.painter().line_segment([c - vec2(d, 0.0), c + vec2(d, 0.0)], s);
            }
            if resp.clicked() {
                ui.ctx().send_viewport_cmd(if i == 0 { ViewportCommand::Close } else { ViewportCommand::Minimized(true) });
            }
        }
    }

    fn rod_card(&self, ui: &egui::Ui, r: Rect, resp: &egui::Response, sel: Sel, lift: f32, t: f32) {
        let p = self.rod(sel);
        let hover = card(ui, r, resp, &p.name, p.accent, self.sel == sel, self.lifted.is_none(), lift, t);
        // A grip, only while it's useful.
        let q = r.shrink2(vec2(4.0, 2.0)).expand(lift * 2.0);
        for i in 0..6 {
            let dot = pos2(q.right() - 19.0 + (i % 2) as f32 * 5.0, q.center().y - 5.0 + (i / 2) as f32 * 5.0);
            ui.painter().circle_filled(dot, 1.3, fade(DIM, hover * 0.9));
        }
    }

    /// The rod list. A click picks a rod, a drag moves it.
    fn rods(&mut self, ui: &mut egui::Ui, running: bool, t: f32) {
        const ROW: f32 = 46.0;
        ui.add_space(4.0);
        let (mut pick, mut dropped) = (None, false);
        egui::ScrollArea::vertical().max_height(ui.available_height() - 58.0).auto_shrink(false).show(ui, |ui| {
            ui.label(RichText::new("  RODS").font(title(11.5)).color(DIM));
            let (list, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW * self.order.len() as f32), Sense::hover());
            let pointer = ui.input(|i| i.pointer.latest_pos());
            let mut held = None;
            for (at, sel) in self.order.clone().into_iter().enumerate() {
                let id = Id::new(("rod", sel));
                // Rows slide to their new place instead of jumping.
                let y = ui.ctx().animate_value_with_time(id.with("y"), at as f32 * ROW, 0.14);
                let mut r = Rect::from_min_size(list.min + vec2(0.0, y), vec2(list.width(), ROW));
                if let (Some((s, grab)), Some(p)) = (self.lifted, pointer) {
                    if s == sel {
                        r = r.translate(vec2(0.0, (p.y - grab).clamp(list.top(), list.bottom() - ROW) - r.top()));
                    }
                }
                let resp = ui.interact(r, id, Sense::click_and_drag());
                if resp.gained_focus() {
                    resp.scroll_to_me(None);
                }
                if resp.clicked() {
                    pick = Some(sel);
                }
                if resp.drag_started() {
                    let from = ui.input(|i| i.pointer.press_origin()).map_or(ROW / 2.0, |p| p.y - r.top());
                    self.lifted = Some((sel, from));
                }
                if resp.drag_stopped() {
                    self.lifted = None;
                    dropped = true;
                }
                let lift = ui.ctx().animate_bool_with_time(id.with("lift"), self.lifted.is_some_and(|l| l.0 == sel), 0.12);
                if self.lifted.is_some_and(|l| l.0 == sel) {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                    held = Some((r, resp, sel, lift, at));
                } else if ui.is_rect_visible(r) {
                    self.rod_card(ui, r, &resp, sel, lift, t);
                }
            }
            // The held rod goes on top, and the others make room for it.
            if let Some((r, resp, sel, lift, at)) = held {
                self.rod_card(ui, r, &resp, sel, lift, t);
                let to = (((r.top() - list.top()) / ROW).round() as usize).min(self.order.len() - 1);
                if to != at {
                    let s = self.order.remove(at);
                    self.order.insert(to, s);
                }
                ui.scroll_to_rect(r.expand(14.0), None);
            }
        });
        if dropped {
            self.save_settings();
        }
        if let (Some(s), false) = (pick, running) {
            self.select(s);
        }
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
        ui.painter().hline(r.left() + 6.0..=r.right() - 6.0, r.center().y, Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(190, 185, 255, 26)));
        let add = egui::Button::new(RichText::new("+  Add my own rod").font(title(13.0)).color(DIM)).frame(false).min_size(vec2(ui.available_width(), 32.0));
        let add = ui.add_enabled(!running, add);
        if add.hovered() || add.has_focus() {
            ui.painter().rect_filled(add.rect, 10.0, Color32::from_rgba_unmultiplied(190, 185, 255, 14));
        }
        if add.clicked() {
            self.design(String::new());
        }
    }

    fn design(&mut self, seen: String) {
        if let Some(c) = self.chat.replace(chat::Chat::new(seen)) {
            self.leaving.extend(c.close());
        }
    }

    /// A rod the hotbar names that isn't in the list, unless it's being ignored.
    fn stranger(&self, s: &Status) -> Option<String> {
        s.unknown.clone().filter(|n| self.settings.auto && !self.settings.ignored.contains(n) && starlight::hotbar::same_rod(n, self.custom.iter().map(|c| c.profile.name.as_str())).is_none())
    }

    fn add_custom(&mut self, p: Profile) {
        self.custom.push(Custom { path: None, profile: p });
        self.order.push(Sel::Custom(self.custom.len() - 1));
        self.select(Sel::Custom(self.custom.len() - 1));
        self.setup = true;
    }

    /// The start button and what the macro is doing.
    #[allow(clippy::too_many_arguments)]
    fn controls(&mut self, ui: &mut egui::Ui, r: Rect, s: &Status, running: bool, t: f32, accent: Color32, ticks: Option<(u8, u8)>) {
        let c = pos2(r.center().x, r.top() + 132.0);
        let resp = ui.interact(Rect::from_center_size(c, Vec2::splat(170.0)), Id::new("orb"), Sense::click());
        let ctx = ui.ctx().clone();
        let hover = ctx.animate_bool_with_time(Id::new("orb-h"), resp.hovered() || resp.has_focus(), 0.2);
        let run = ctx.animate_bool_with_time(Id::new("orb-r"), running, 0.6);
        let press = ctx.animate_bool_with_time(Id::new("orb-p"), resp.is_pointer_button_down_on(), 0.08);
        let p = ui.painter().clone();
        sky::orb(&p, c, t, accent, hover, run, press, ticks);
        p.text(c + vec2(0.0, 19.0), Align2::CENTER_CENTER, if running { "STOP" } else { "START" }, title(18.0), mix(Color32::WHITE, sky::STOP, run * 0.5));
        sky::keycap(&p, c + vec2(0.0, 45.0), "F6", 12.0, TEXT);
        if resp.clicked() {
            if running { self.shared.stop.store(true, Relaxed) } else { self.start() }
        }

        let phase = if s.phase.is_empty() || !running { "Ready" } else { s.phase };
        let text = p.layout_no_wrap(phase.into(), title(15.0), mix(TEXT, accent, 0.25));
        let pill = Rect::from_center_size(pos2(r.center().x, r.top() + 283.0), vec2(text.size().x + 46.0, 30.0));
        p.rect_filled(pill, 15.0, Color32::from_rgba_unmultiplied(190, 185, 255, 12));
        let light = mix(DIM, sky::STOP, run);
        let dot = pos2(pill.left() + 17.0, pill.center().y);
        sky::glow(&p, dot, Vec2::splat(12.0), light, run * (0.5 + 0.4 * (t * 2.8).sin()));
        p.circle_filled(dot, 3.5, light);
        p.galley(pos2(dot.x + 12.0, pill.center().y - text.size().y / 2.0), text, TEXT);
    }

    /// The live bar, the time and up to three more numbers. Returns the bar's place.
    fn readout(&mut self, ui: &mut egui::Ui, r: Rect, t: f32, accent: Color32, bar: bool, stats: Vec<(&str, String)>) -> Rect {
        let p = ui.painter().clone();
        let track = Rect::from_min_size(pos2(r.left() + MARGIN, r.top() + 314.0), vec2(r.width() - 2.0 * MARGIN, 38.0));
        if bar {
            let v = self.reel;
            sky::reel(&p, track, t, accent, Some((v[0], v[1])), Some(v[2]), v[3]);
        }
        let secs = self.elapsed.as_secs();
        let mut stats = stats;
        // An hourly rate from the first few seconds would be nonsense.
        if let Some(("REELS" | "CAUGHT", n)) = stats.first() {
            let rate = if secs >= 30 { n.parse().unwrap_or(0.0) * 3600.0 / secs as f32 } else { 0.0 };
            stats.insert(2, ("PER HOUR", format!("{rate:.0}/hr")));
        }
        stats.insert(stats.len().min(2), ("TIME", format!("{}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)));
        let w = (track.width() - 10.0 * (stats.len() - 1) as f32) / stats.len() as f32;
        for (i, (name, value)) in stats.iter().enumerate() {
            let q = Rect::from_min_size(pos2(track.left() + i as f32 * (w + 10.0), r.top() + 366.0), vec2(w, 64.0));
            p.rect_filled(q, 12.0, Color32::from_rgba_unmultiplied(185, 180, 255, 6));
            figures(&p, q.center() - vec2(0.0, 9.0), value);
            p.text(q.center() + vec2(0.0, 17.0), Align2::CENTER_CENTER, name, title(10.0), DIM);
            if *name == "PER HOUR" {
                ui.interact(q, Id::new("rate"), Sense::hover()).on_hover_text("Reels per hour. Starts counting after 30 seconds.");
            }
        }
        track
    }

    /// The screen while the rod is recognised by itself.
    fn auto_screen(&mut self, ui: &mut egui::Ui, main: Rect, s: &Status, running: bool, t: f32, accent: Color32) {
        let p = ui.painter().clone();
        let top = pos2(main.center().x, main.top() + 38.0);
        p.text(top, Align2::CENTER_CENTER, "Auto", title(28.0), Color32::WHITE);
        let rod = s.rod.as_ref().filter(|_| running);
        let (line, color) = if !self.message.is_empty() {
            (self.message.clone(), Color32::from_rgb(255, 215, 120))
        } else if let Some(rod) = rod {
            (rod.clone(), mix(TEXT, accent, 0.5))
        } else {
            ("Reads your rod from the hotbar".into(), DIM)
        };
        p.text(top + vec2(0.0, 30.0), Align2::CENTER_CENTER, line, FontId::proportional(14.5), color);
        let at = Rect::from_min_size(pos2(main.right() - 150.0, main.top() + 22.0), vec2(130.0, 32.0));
        let tip = "Hold a rod and Starlight fishes with it until it knows its bar, then asks if you want the macro. Also fixes a rod that doesn't play right.";
        let mut corner = ui.new_child(egui::UiBuilder::new().max_rect(at).layout(egui::Layout::right_to_left(egui::Align::Center)).id_salt("record"));
        if corner.add_enabled(!running && self.pop.is_none(), egui::Button::new("Learn my rod").min_size(vec2(0.0, 30.0))).on_hover_text(tip).clicked() {
            self.start_with(Some(format!("My rod {}", self.custom.len() + 1)));
        }
        // As wide as it is beside the list, in the middle.
        let body = Rect::from_center_size(pos2(main.center().x, 0.0), vec2(main.width().min(786.0), 0.0));
        let body = Rect::from_min_max(pos2(body.left(), main.top() + 84.0), pos2(body.right(), main.bottom()));
        self.fish_tab(ui, body, s, running, t, accent);
    }

    fn fish_tab(&mut self, ui: &mut egui::Ui, r: Rect, s: &Status, running: bool, t: f32, accent: Color32) {
        let style = self.profile().reel_style;
        let ticks = match style {
            ReelStyle::Fabulous => Some(s.ticks.unwrap_or((0, 3))),
            ReelStyle::Stellarwave => Some(s.ticks.unwrap_or((0, 12))),
            _ => None,
        };
        self.controls(ui, r, s, running, t, accent, ticks);
        let p = ui.painter().clone();
        let before = self.settings.clone();
        if let Some(name) = self.stranger(s) {
            let at = Rect::from_min_size(pos2(r.left() + MARGIN, r.top() + 2.0), vec2(230.0, 130.0));
            let mut top = ui.new_child(egui::UiBuilder::new().max_rect(at).id_salt("stranger"));
            top.label(RichText::new(format!("\"{name}\" isn't in your rods.")).color(Color32::from_rgb(255, 215, 120)));
            top.horizontal(|ui| {
                if ui.button("Learn this rod").clicked() {
                    self.start();
                }
                if ui.button("Ignore").clicked() {
                    self.settings.ignored.push(name.clone());
                }
            });
        }

        let special = match style {
            ReelStyle::BlackFairy => Some(("STRIKES", s.strikes.to_string())),
            ReelStyle::Lullaby => Some(("NOTES HIT", s.clicks.to_string())),
            ReelStyle::Stellarwave => Some(("SIGNS CLICKED", s.clicks.to_string())),
            ReelStyle::Pinion => Some(("NOTES CAUGHT", s.clicks.to_string())),
            ReelStyle::Noiseform => Some(("ZONES HIT", s.clicks.to_string())),
            ReelStyle::Dreambreaker => Some(("PROGRESS", s.ticks.map_or("-".into(), |t| format!("{}%", t.0)))),
            _ => None,
        };
        let mut stats = vec![("REELS", s.reels.to_string()), ("CASTS", s.casts.to_string())];
        stats.extend(special);
        let track = self.readout(ui, r, t, accent, true, stats);

        let below = Rect::from_min_max(pos2(track.left(), r.top() + 444.0), pos2(track.right(), r.bottom() - 8.0));
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(below));
        ui.add_enabled_ui(!running, |ui| match style {
            ReelStyle::BlackFairy => {
                ui.horizontal(|ui| {
                    ui.label("Special action key");
                    for (k, n) in [(StrikeKey::Shift, "Shift"), (StrikeKey::Ctrl, "Ctrl"), (StrikeKey::Alt, "Alt"), (StrikeKey::Space, "Space"), (StrikeKey::F, "F")] {
                        ui.selectable_value(&mut self.settings.strike_key, k, n);
                    }
                });
            }
            ReelStyle::Lullaby if !self.settings.auto => {
                ui.horizontal(|ui| {
                    ui.label("Melody");
                    for (i, n) in MELODIES.iter().enumerate() {
                        ui.selectable_value(&mut self.settings.melody, i, *n);
                    }
                });
            }
            _ => {}
        });
        if before != self.settings {
            self.save_settings();
        }
        let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
        let (font, keys) = (FontId::proportional(13.0), self.profile().shake_mode == ShakeMode::Navigation);
        let text = if keys {
            "Equip your rod and face the water. In Roblox settings, turn on UI Navigation Toggle with the"
        } else {
            "Equip your rod and face the water."
        };
        let mut at = line.left_center();
        if self.settings.auto {
            // Everything else is centered there too.
            let wide = p.layout_no_wrap(text.into(), font.clone(), DIM).size().x + if keys { 60.0 } else { 0.0 };
            at.x = line.center().x - wide / 2.0;
        }
        let a = p.text(at, Align2::LEFT_CENTER, text, font.clone(), DIM);
        if keys {
            let k = sky::keycap(&p, pos2(a.right() + 20.0, at.y), "\\", 13.0, TEXT);
            p.text(pos2(k.right() + 8.0, at.y), Align2::LEFT_CENTER, "key.", font, DIM);
        }
    }

    fn setup_tab(&mut self, ui: &mut egui::Ui) {
        let Sel::Custom(i) = self.sel else {
            ui.add_space(12.0);
            ui.label("Built-in rods stay as they are. Make a copy to change colors or tuning.");
            if ui.button("Make my own copy").clicked() {
                let mut p = self.profile().clone();
                p.name = format!("My {}", p.name);
                self.add_custom(p);
            }
            return;
        };
        let mut deleted = false;
        ui.horizontal(|ui| {
            ui.label("Name");
            ui.text_edit_singleline(&mut self.custom[i].profile.name);
            ui.color_edit_button_srgb(&mut self.custom[i].profile.accent).on_hover_text("Glow color");
            if ui.button("Save").clicked() {
                self.message = match profile::save_custom(&mut self.custom[i]) {
                    Ok(()) => "Saved.".into(),
                    Err(e) => format!("Couldn't save: {e}"),
                };
                self.save_settings();
            }
            let text = if self.confirm_delete { "Really delete?" } else { "Delete" };
            if ui.button(text).clicked() {
                if !self.confirm_delete {
                    self.confirm_delete = true;
                    return;
                }
                self.confirm_delete = false;
                if let Some(Err(e)) = self.custom[i].path.as_ref().map(std::fs::remove_file) {
                    self.message = format!("Couldn't delete: {e}");
                    return;
                }
                deleted = true;
            }
        });
        if deleted {
            self.custom.remove(i);
            self.order.retain(|s| *s != Sel::Custom(i));
            for s in &mut self.order {
                if let Sel::Custom(n) = s {
                    *n -= (*n > i) as usize;
                }
            }
            self.sel = Sel::Builtin(0);
            self.save_settings();
            return;
        }
        ui.horizontal(|ui| {
            ui.strong("1.");
            let busy = self.shared.capturing.load(Relaxed);
            if ui.add_enabled(!busy, egui::Button::new("Capture a catch (F7)")).clicked() {
                self.capture();
            }
            ui.label("Press F7 when the reel appears, then reel by hand for 12 seconds.");
        });
        if !self.frames.is_empty() {
            self.calibrate(ui, i);
        }
        ui.separator();
        chat::extras(ui, &mut self.custom[i]);
        let p = &mut self.custom[i].profile;
        ui.horizontal(|ui| {
            ui.label("Bar type");
            ui.selectable_value(&mut p.bar_mode, BarMode::Fill, "Solid or gradient");
            ui.selectable_value(&mut p.bar_mode, BarMode::Edges, "See-through (left edge, then right edge)");
        });
        let before = (p.bar_mode, p.bar_colors.clone(), p.bar_tolerance);
        swatches(ui, "Bar colors", &mut p.bar_colors, &mut p.bar_tolerance);
        if before != (p.bar_mode, p.bar_colors.clone(), p.bar_tolerance) {
            p.shape = None; // colors set by hand count for more than what was learned
        }
        swatches(ui, "Fish colors", &mut p.fish_colors, &mut p.fish_tolerance);
        ui.collapsing("Tuning", |ui| {
            let mut s = |v: &mut f32, r: std::ops::RangeInclusive<f32>, t: &str| { ui.add(egui::Slider::new(v, r).text(t)); };
            s(&mut p.lookahead, 0.0..=0.6, "Braking (raise if the bar overshoots)");
            s(&mut p.deadband, 0.0..=0.05, "Tap zone");
            s(&mut p.fish_max_width, 0.005..=0.08, "Widest fish marker");
            s(&mut p.cast_hold, 0.1..=3.0, "Cast hold (s)");
            s(&mut p.bobber_wait, 0.0..=5.0, "Wait after cast (s)");
            s(&mut p.shake_interval, 0.01..=0.5, "Shake interval (s)");
            s(&mut p.shake_timeout, 5.0..=120.0, "Recast if no bite (s)");
            s(&mut p.after_reel_wait, 0.0..=8.0, "Wait after reel (s)");
            ui.horizontal(|ui| {
                ui.label("Shake");
                for (m, t) in [(ShakeMode::Navigation, "Navigation"), (ShakeMode::Click, "Click (experimental)"), (ShakeMode::Wait, "Do nothing")] {
                    ui.selectable_value(&mut p.shake_mode, m, t);
                }
            });
        });
    }

    fn calibrate(&mut self, ui: &mut egui::Ui, i: usize) {
        let last = self.frames.len() - 1;
        ui.horizontal(|ui| {
            ui.strong("2.");
            ui.selectable_value(&mut self.pick, Pick::Bar, "Click your bar");
            ui.selectable_value(&mut self.pick, Pick::Fish, "Click the fish marker");
            ui.selectable_value(&mut self.pick, Pick::Track, "Drag around the reel track");
            ui.add(egui::Slider::new(&mut self.frame, 0..=last).text("frame"));
        });
        let f = &self.frames[self.frame];
        if self.uploaded != Some(self.frame) {
            upload(ui.ctx(), &mut self.snap_tex, "snap", f);
            self.uploaded = Some(self.frame);
        }
        let w = ui.available_width();
        let (r, resp) = ui.allocate_exact_size(Vec2::new(w, w * f.h as f32 / f.w as f32), Sense::click_and_drag());
        egui::Image::new(self.snap_tex.as_ref().unwrap()).paint_at(ui, r);

        let p = &mut self.custom[i].profile;
        let to_window = |q: Pos2| {
            let (x, y) = ((q.x - r.left()) / r.width(), (q.y - r.top()) / r.height());
            [x.clamp(0.0, 1.0), SNAP[1] + y.clamp(0.0, 1.0) * (SNAP[3] - SNAP[1])]
        };
        let to_ui = |x: f32, y: f32| {
            Pos2::new(r.left() + x * r.width(), r.top() + (y - SNAP[1]) / (SNAP[3] - SNAP[1]) * r.height())
        };
        if let (true, Some(q)) = (resp.clicked(), resp.interact_pointer_pos()) {
            let x = (((q.x - r.left()) / r.width()) * f.w as f32).clamp(0.0, f.w as f32 - 1.0) as usize;
            let y = (((q.y - r.top()) / r.height()) * f.h as f32).clamp(0.0, f.h as f32 - 1.0) as usize;
            let list = match self.pick {
                Pick::Bar => Some(&mut p.bar_colors),
                Pick::Fish => Some(&mut p.fish_colors),
                Pick::Track => None,
            };
            if let Some(list) = list.filter(|l| !l.contains(&f.rgb(x, y))) {
                list.push(f.rgb(x, y));
                if self.pick == Pick::Bar { p.shape = None; }
            }
        }
        if self.pick == Pick::Track {
            if resp.drag_started() {
                self.drag = ui.input(|i| i.pointer.press_origin());
            }
            if let (Some(a), Some(b)) = (self.drag, resp.interact_pointer_pos()) {
                let (a, b) = (to_window(a), to_window(b));
                if (a[0] - b[0]).abs() > 0.02 && (a[1] - b[1]).abs() > 0.004 {
                    p.track = [a[0].min(b[0]), a[1].min(b[1]), a[0].max(b[0]), a[1].max(b[1])];
                    (p.bar_track, p.fish_track, p.fish_alt, p.bar_also, p.shape) = (None, None, None, None, None);
                }
            }
            if resp.drag_stopped() {
                self.drag = None;
            }
        }
        let t = p.track;
        let track = Rect::from_min_max(to_ui(t[0], t[1]), to_ui(t[2], t[3]));
        ui.painter().rect_stroke(track, 0.0, Stroke::new(1.0_f32, Color32::YELLOW), StrokeKind::Outside);
        let see = |f: &Frame| detect(f, SNAP, p);
        overlay(ui, track, see(f));
        let hits = self.frames.iter().filter(|f| see(f).complete()).count();
        ui.label(format!(
            "3. Bar and fish both found in {hits} of {} frames. Aim for every frame that shows the reel.",
            self.frames.len()
        ));
    }

    fn tabs(&mut self, ui: &mut egui::Ui, r: Rect, accent: Color32) {
        let slide = ui.ctx().animate_bool_with_time(Id::new("tab"), self.setup, 0.22);
        let (w, h) = (92.0, 34.0);
        let r = Rect::from_min_size(pos2(r.right() - w * 2.0 - MARGIN, r.top() + 24.0), vec2(w * 2.0, h));
        // A groove cut into the card, with the active half raised out of it.
        let p = ui.painter().clone();
        p.rect_filled(r, 11.0, Color32::from_rgba_unmultiplied(2, 2, 10, 190));
        let pill = Rect::from_min_size(r.min + vec2(slide * w, 0.0), vec2(w, h)).shrink(3.0);
        p.rect_filled(pill, 8.0, mix(Color32::from_rgb(26, 24, 52), accent, 0.42));
        p.hline(pill.left() + 8.0..=pill.right() - 8.0, pill.top() + 0.5, Stroke::new(1.0_f32, fade(mix(accent, Color32::WHITE, 0.5), 0.55)));
        for (i, name) in ["Fish", "Set up"].into_iter().enumerate() {
            let q = Rect::from_min_size(r.min + vec2(i as f32 * w, 0.0), vec2(w, h));
            let resp = ui.interact(q, Id::new(name), Sense::click());
            if resp.clicked() {
                self.setup = i == 1;
            }
            let on = if i == 1 { slide } else { 1.0 - slide };
            let lift = if resp.hovered() || resp.has_focus() { 0.5 } else { 0.0 };
            p.text(q.center(), Align2::CENTER_CENTER, name, title(13.5), mix(DIM, Color32::WHITE, on.max(lift)));
        }
    }

    /// Shows the rod that was recognised, and remembers it.
    fn follow(&mut self, s: &Status) {
        let sel = s.rod.as_ref().filter(|n| **n != self.profile().name)
            .and_then(|n| {
                self.custom.iter().position(|c| c.profile.name == *n).map(Sel::Custom)
                    .or(self.builtin.iter().position(|p| p.name == *n).map(Sel::Builtin))
            });
        if let Some(sel) = sel {
            self.sel = sel;
            self.save_settings();
        }
    }

    /// Reads the engine and eases the display toward it.
    fn sync(&mut self, dt: f32, t: f32, running: bool) -> Status {
        let mut s = self.shared.status.lock().unwrap().clone();
        if self.demo {
            let f = 0.5 + 0.28 * (t * 0.9).sin() + 0.1 * (t * 2.3).sin();
            let b = 0.5 + 0.28 * (t * 0.9 - 0.2).sin();
            s.detection = Detection { bar: Some((b - 0.18, b + 0.18)), fish: Some(f) };
            (s.phase, s.reels, s.casts, s.strikes, s.clicks) = ("Demo: no input is sent", 128, 131, 96, 412);
            s.ticks = Some(if self.game == Some(Game::RellSeas) { (3, 5) } else if self.profile().reel_style == ReelStyle::Stellarwave { (t as u8 % 13, 12) } else { (2, 3) });
            self.elapsed = Duration::from_secs(3725);
        } else if let (true, Some(at)) = (running, self.started) {
            self.elapsed = at.elapsed();
        }
        let k = 1.0 - (-dt * 18.0).exp();
        let ease = |v: &mut f32, to: f32| *v += (to - *v) * k;
        if let Some((a, b)) = s.detection.bar {
            ease(&mut self.reel[0], a);
            ease(&mut self.reel[1], b);
        }
        if let Some(f) = s.detection.fish {
            ease(&mut self.reel[2], f);
        }
        let seen = running && s.detection.complete();
        self.reel[3] += ((seen as u8 as f32) - self.reel[3]) * (1.0 - (-dt * 7.0).exp());
        let to = match self.game {
            None => [160, 150, 255],
            // Nobody knows the rod yet.
            Some(Game::Fisch) if self.settings.auto && !self.setup && !running => [160, 150, 255],
            Some(Game::Fisch) => self.profile().accent,
            Some(Game::RellSeas) => self.task().accent,
        };
        for i in 0..3 {
            self.accent[i] += (to[i] as f32 - self.accent[i]) * (1.0 - (-dt * 6.0).exp());
        }
        s
    }
}

fn swatches(ui: &mut egui::Ui, label: &str, colors: &mut Vec<Rgb>, tolerance: &mut u8) {
    ui.horizontal(|ui| {
        ui.label(label);
        let mut remove = None;
        for (i, c) in colors.iter().enumerate() {
            let b = egui::Button::new("  ").fill(Color32::from_rgb(c[0], c[1], c[2]));
            if ui.add(b).on_hover_text("Click to remove").clicked() {
                remove = Some(i);
            }
        }
        if let Some(i) = remove {
            colors.remove(i);
        }
        ui.add(egui::Slider::new(tolerance, 0..=80).text("tolerance"));
    });
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.painted += 1;
        let running = (self.demo && self.game.is_some()) || self.shared.running.load(Relaxed);
        if self.shared.want_start.swap(false, Relaxed) {
            self.start();
        }
        if matches!(self.pop, Some(popup::Pop::Recording(_))) && self.shared.want_capture.swap(false, Relaxed) {
            self.shared.record_stop.store(true, Relaxed);
        }
        if self.shared.want_capture.swap(false, Relaxed) && self.game == Some(Game::Fisch) && self.setup && matches!(self.sel, Sel::Custom(_)) {
            self.capture();
        }
        let captured = self.shared.captured.lock().unwrap().take();
        if let Some(frames) = captured {
            self.message = if frames.is_empty() { "Couldn't capture: is Roblox open?".into() } else { String::new() };
            (self.frame, self.uploaded, self.frames) = (frames.len() / 2, None, frames);
        }
        let t = self.born.elapsed().as_secs_f32();
        let dt = ctx.input(|i| i.unstable_dt).min(0.3);
        let s = self.sync(dt, t, running);
        if running && !self.demo && self.settings.auto && self.game == Some(Game::Fisch) {
            self.follow(&s);
        }
        let accent = Color32::from_rgb(self.accent[0] as u8, self.accent[1] as u8, self.accent[2] as u8);
        ctx.style_mut(|s| {
            s.visuals.selection.bg_fill = fade(accent, 0.5);
            s.visuals.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
        });

        // --demo toggle switches back and forth, to watch the window change size.
        if self.demo && std::env::args().nth(2).as_deref() == Some("toggle") {
            self.settings.minimal = t as u32 / 3 % 2 == 1;
        }
        let small = self.settings.minimal && self.game.is_some() && self.chat.is_none();
        if small != self.small {
            self.small = small;
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(if small { SMALL } else { FULL }));
            // The small one stays over the game without taking the keyboard from it.
            ctx.send_viewport_cmd(ViewportCommand::WindowLevel(if small { egui::WindowLevel::AlwaysOnTop } else { egui::WindowLevel::Normal }));
        }
        if self.painted > 2 {
            win::stay_behind("Starlight", small);
        }
        self.learned(&s, running);
        self.popup(ctx);
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| {
            let full = ui.max_rect();
            if small {
                return self.compact(ui, full, &s, running);
            }
            sky::backdrop(ui.painter(), full, t, accent, if running { 1.0 } else { 0.0 });
            self.title_bar(ui, Rect::from_min_size(full.min, vec2(full.width(), 54.0)), t, accent, running);
            ui.set_opacity(ui.ctx().animate_bool_with_time(Id::new("screen"), true, 0.3));
            let Some(game) = self.game else { return self.menu(ui, full, t) };
            let rell = game == Game::RellSeas;


            // Auto picks the rod, so there's no list to choose from.
            let auto = !rell && self.settings.auto && !self.setup;
            let mut main = Rect::from_min_max(full.min + vec2(16.0, 56.0), full.max - Vec2::splat(16.0));
            if !auto {
                let side = Rect::from_min_max(main.min, pos2(full.left() + 264.0, main.bottom()));
                panel(ui.painter(), side, accent);
                let mut list = ui.new_child(egui::UiBuilder::new().max_rect(side.shrink(10.0)).id_salt("rods"));
                if rell { self.tasks(&mut list, running, t) } else { self.rods(&mut list, running, t) }
                main.min.x = side.right() + 14.0;
            }
            panel(ui.painter(), main, accent);
            if auto && self.chat.is_none() {
                return self.auto_screen(ui, main, &s, running, t, accent);
            }
            let at = main.min + vec2(MARGIN, 41.0);
            ui.painter().text(at, Align2::LEFT_CENTER, if rell { self.task().name } else if self.chat.is_some() { "New rod" } else { &self.profile().name }, title(26.0), Color32::WHITE);
            if !self.message.is_empty() {
                ui.painter().text(at + vec2(0.0, 27.0), Align2::LEFT_CENTER, &self.message, FontId::proportional(13.5), Color32::from_rgb(255, 215, 120));
            }
            if !rell && self.chat.is_none() {
                self.tabs(ui, main, accent);
            }

            let body = Rect::from_min_max(main.min + vec2(0.0, 84.0), main.max);
            if rell {
                self.rell_tab(ui, body, &s, running, t, accent);
            } else if self.chat.is_some() {
                let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(body.shrink2(vec2(MARGIN, 8.0))).id_salt("chat"));
                self.chat_tab(&mut ui, accent);
            } else if self.setup {
                let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(body.shrink2(vec2(MARGIN, 8.0))).id_salt("setup"));
                egui::ScrollArea::vertical().auto_shrink(false).show(&mut ui, |ui| {
                    ui.add_enabled_ui(!running, |ui| self.setup_tab(ui));
                });
            } else {
                self.fish_tab(ui, body, &s, running, t, accent);
            }
        });
        // egui takes about 16 ms off this, so 32 means 60 frames a second.
        // Full speed only while you're looking at it, so Roblox keeps its frames.
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        ctx.request_repaint_after(Duration::from_millis(if focused { 32 } else if running { 100 } else { 250 }));
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        if self.demo {
            eprintln!("{:.0} fps", self.painted as f32 / self.born.elapsed().as_secs_f32());
        }
        if let Some(c) = self.chat.take() {
            self.leaving.extend(c.close());
        }
        // Lets the chatbot stop as well, but never keeps the app from closing for long.
        let began = Instant::now();
        while self.leaving.iter().any(|w| !w.is_finished()) && began.elapsed() < Duration::from_secs(6) {
            thread::sleep(Duration::from_millis(50));
        }
        self.shared.stop.store(true, Relaxed);
        if let Some(w) = self.worker.take() {
            let _ = w.join(); // lets the engine release the mouse
        }
    }
}

/// The app icon: a white star on a violet glow.
fn icon() -> egui::IconData {
    eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).expect("the built-in icon is a valid PNG")
}

fn main() -> eframe::Result {
    // starlight.exe --pack <folder> <new exe> makes an exe that carries the chatbot.
    let args: Vec<String> = std::env::args().collect();
    if let [_, flag, dir, out] = args.as_slice() {
        if flag == "--pack" {
            let done = std::env::current_exe().and_then(|e| starlight::pack::pack(&e, dir.as_ref(), out.as_ref()));
            std::process::exit(done.is_err() as i32);
        }
    }
    let demo = std::env::args().any(|a| a == "--demo");
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(FULL).with_resizable(false).with_decorations(false).with_icon(icon()),
        centered: true,
        ..Default::default()
    };
    eframe::run_native("Starlight", options, Box::new(move |cc| {
        let mut app = App::new(&cc.egui_ctx, demo);
        // For looking at one screen: --demo "Lullaby", or --demo setup
        if let (true, Some(want)) = (demo, std::env::args().nth(2)) {
            // --demo "Lullaby" idle shows a rod before it's started.
            app.demo = std::env::args().nth(3).is_none();
            app.game = Some(Game::Fisch);
            if want == "menu" {
                app.game = None;
            } else if want == "auto" {
                app.settings.auto = true;
            } else if want == "minimal" {
                app.settings.minimal = true;
            } else if want.starts_with("popup") {
                app.new_name = if want == "popup" { "Maelstrom" } else { "Apollo's Sunshot" }.into();
                app.pop = Some(match want.as_str() {
                    "popup-recording" => popup::Pop::Recording(Instant::now()),
                    "popup-made" => popup::Pop::Made(Box::new(popup::example())),
                    "popup-failed" => popup::Pop::Failed("I couldn't make out the bar and the fish.".into()),
                    _ => popup::Pop::Learning,
                });
            } else if want == "designer" {
                app.design("Kraken Rod".into());
            } else if want == "chat-live" {
                app.chat = Some(chat::Chat::live(&cc.egui_ctx));
            } else if want == "chat" {
                app.chat = Some(chat::Chat::example(&cc.egui_ctx));
            } else if let Some(k) = TASKS.iter().find(|k| k.name == want) {
                (app.game, app.settings.activity) = (Some(Game::RellSeas), k.what);
            } else if let Some(i) = app.builtin.iter().position(|p| p.name == want) {
                app.sel = Sel::Builtin(i);
            } else if want == "setup" {
                app.add_custom(Profile::default());
                app.demo = false;
                // A made-up capture of a plain white bar, to try the color picker on.
                app.frames = (0..SNAP_COUNT).map(|i| {
                    let (w, h) = (1920, 432);
                    let mut f = Frame { w, h, data: vec![45; w * h * 4] };
                    let bar = 640 + i * 6;
                    for y in 262..290 {
                        for x in 579..1341 {
                            let c = if (900..908).contains(&x) { [91, 75, 67] } else if (bar..bar + 270).contains(&x) { [255; 3] } else { [30; 3] };
                            f.data[(y * w + x) * 4..][..3].copy_from_slice(&c);
                        }
                    }
                    f
                }).collect();
            }
        }
        Ok(Box::new(app))
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One frame of the rod list, alone in a tall window.
    fn frame(app: &mut App, ctx: &egui::Context, events: Vec<egui::Event>, clock: &mut f64) {
        *clock += 0.05;
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(230.0, 1200.0));
        let input = egui::RawInput { screen_rect: Some(screen), time: Some(*clock), events, ..Default::default() };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| app.rods(ui, false, 0.0));
        });
    }

    fn names(app: &App) -> Vec<String> {
        app.order.iter().map(|&s| app.rod(s).name.clone()).collect()
    }

    #[test]
    fn dragging_a_rod_moves_it_and_the_order_is_remembered() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, false);
        app.order = (0..app.builtin.len()).map(Sel::Builtin).collect();
        app.sel = Sel::Builtin(5);
        let (before, mut clock) = (names(&app), 0.0);
        let press = |y: f32, pressed: bool| egui::Event::PointerButton { pos: pos2(100.0, y), button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let row = |i: usize| 48.0 + 46.0 * i as f32;
        frame(&mut app, &ctx, vec![], &mut clock);
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(pos2(100.0, row(2)))], &mut clock);
        frame(&mut app, &ctx, vec![press(row(2), true)], &mut clock);
        for i in 1..=20 {
            frame(&mut app, &ctx, vec![egui::Event::PointerMoved(pos2(100.0, row(2) + 46.0 * 5.0 * i as f32 / 20.0))], &mut clock);
        }
        frame(&mut app, &ctx, vec![press(row(7), false)], &mut clock);
        frame(&mut app, &ctx, vec![], &mut clock);
        let mut want = before.clone();
        let moved = want.remove(2);
        want.insert(7, moved);
        assert_eq!(names(&app), want);
        assert!(app.sel == Sel::Builtin(5), "a drag must not pick the rod");
        // A plain click still picks.
        frame(&mut app, &ctx, vec![press(row(0), true)], &mut clock);
        frame(&mut app, &ctx, vec![press(row(0), false)], &mut clock);
        frame(&mut app, &ctx, vec![], &mut clock);
        assert!(app.sel == app.order[0]);
        assert_eq!(names(&App::new(&egui::Context::default(), false)), want);
    }

    #[test]
    fn the_menu_opens_each_game_and_comes_back() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, false);
        assert!(app.game.is_none(), "it starts on the menu");
        let mut clock = 0.0;
        let mut show = |app: &mut App, events: Vec<egui::Event>| {
            clock += 0.05;
            let screen = Rect::from_min_size(Pos2::ZERO, vec2(1080.0, 700.0));
            let input = egui::RawInput { screen_rect: Some(screen), time: Some(clock), events, ..Default::default() };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| {
                    app.title_bar(ui, Rect::from_min_size(Pos2::ZERO, vec2(1080.0, 54.0)), 0.0, TEXT, false);
                    if app.game.is_none() {
                        app.menu(ui, screen, 0.0);
                    }
                });
            });
        };
        let mut click = |app: &mut App, x: f32, y: f32| {
            let pos = pos2(x, y);
            let press = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            for e in [vec![], vec![egui::Event::PointerMoved(pos)], vec![press(true)], vec![press(false)], vec![]] {
                show(app, e);
            }
        };
        for (x, game) in [(320.0, Game::Fisch), (760.0, Game::RellSeas)] {
            click(&mut app, x, 400.0);
            assert_eq!(app.game, Some(game));
            click(&mut app, 262.0, 27.0);
            assert_eq!(app.game, None);
        }
    }

    #[test]
    fn pressing_a_button_in_the_small_window_never_drags_it() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, true);
        (app.game, app.settings.minimal) = (Some(Game::Fisch), true);
        let mut drags = 0;
        for (n, x) in [(0, 60.0), (1, 60.0), (2, 70.0), (3, 90.0), (4, 90.0)] {
            let at = pos2(x, 95.0);
            let mut events = vec![egui::Event::PointerMoved(at)];
            if n == 1 || n == 4 {
                events.push(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: n == 1, modifiers: Default::default() });
            }
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SMALL)), time: Some(n as f64 * 0.1), events, ..Default::default() };
            let out = ctx.run(input, |ctx| eframe::App::update(&mut app, ctx, &mut eframe::Frame::_new_kittest()));
            drags += out.viewport_output.values().flat_map(|v| &v.commands).filter(|c| matches!(c, ViewportCommand::StartDrag)).count();
        }
        assert_eq!(drags, 0);
    }

    #[test]
    fn done_ends_the_recording_and_shows_the_rod() {
        for (f7, fails) in [(false, false), (true, false), (false, true)] {
            let ctx = egui::Context::default();
            let mut app = App::new(&ctx, true);
            let (tell, news) = std::sync::mpsc::channel();
            (app.game, app.recorded) = (Some(Game::Fisch), Some(news));
            app.pop = Some(popup::Pop::Recording(Instant::now()));
            let look = |app: &mut App| for _ in 0..5 {
                let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, FULL)), ..Default::default() };
                let _ = ctx.run(input, |ctx| eframe::App::update(app, ctx, &mut eframe::Frame::_new_kittest()));
            };
            look(&mut app);
            assert!(matches!(app.pop, Some(popup::Pop::Recording(_))));
            if f7 { app.shared.want_capture.store(true, Relaxed) } else { app.shared.record_stop.store(true, Relaxed) }
            look(&mut app);
            assert!(matches!(app.pop, Some(popup::Pop::Working(_))));
            if fails { drop(tell) } else { tell.send((Default::default(), Ok(popup::example()))).unwrap() }
            look(&mut app);
            assert!(if fails { matches!(app.pop, Some(popup::Pop::Failed(_))) } else { matches!(app.pop, Some(popup::Pop::Made(_))) });
        }
    }

    #[test]
    fn learning_a_rod_shows_itself_and_then_asks() {
        for fails in [false, true] {
            let ctx = egui::Context::default();
            let mut app = App::new(&ctx, true);
            (app.game, app.demo) = (Some(Game::Fisch), false);
            app.shared.running.store(true, Relaxed);
            app.shared.status.lock().unwrap().learning = Some("Blade Of Glorp".into());
            let look = |app: &mut App| for _ in 0..3 {
                let s = app.shared.status.lock().unwrap().clone();
                let running = app.shared.running.load(Relaxed);
                app.learned(&s, running);
                let _ = ctx.run(egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, FULL)), ..Default::default() }, |ctx| app.popup(ctx));
            };
            look(&mut app);
            assert!(matches!(app.pop, Some(popup::Pop::Learning)) && app.new_name == "Blade Of Glorp");
            let result = if fails { Err("No fish took the bait.".into()) } else { Ok(popup::example()) };
            let made = starlight::engine::Made { name: "Blade Of Glorp".into(), result, pictures: vec![] };
            {
                let mut s = app.shared.status.lock().unwrap();
                (s.learning, s.made) = (None, Some(std::sync::Arc::new(made)));
            }
            app.shared.stop.store(true, Relaxed);
            app.shared.running.store(false, Relaxed);
            look(&mut app);
            assert!(if fails { matches!(app.pop, Some(popup::Pop::Failed(_))) } else { matches!(app.pop, Some(popup::Pop::Made(_))) });
        }
    }

    #[test]
    fn old_settings_still_load() {
        let s: Settings = serde_json::from_str(r#"{"rod":"Lullaby","strike_key":"Ctrl","melody":2,"order":["Lullaby"]}"#).unwrap();
        assert!(s.rod == "Lullaby" && s.melody == 2 && s.activity == Activity::Fishing);
    }
}
