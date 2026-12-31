//! The painted parts of the Starlight look. Everything is a function of time,
//! so nothing is simulated or stored between frames.
use eframe::egui::{
    epaint::{Mesh, PathShape, PathStroke, Vertex, WHITE_UV},
    pos2, vec2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2,
};
use std::f32::consts::TAU;

/// The color of a running macro.
pub const STOP: Color32 = Color32::from_rgb(255, 98, 120);

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t.clamp(0.0, 1.0)) as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

pub fn fade(c: Color32, a: f32) -> Color32 {
    c.gamma_multiply(a.clamp(0.0, 1.0))
}

/// Cheap repeatable noise in 0..1.
fn hash(i: u32) -> f32 {
    let mut x = i.wrapping_mul(0x9E37_79B9) ^ 0x5bd1_e995;
    x = (x ^ (x >> 15)).wrapping_mul(0x85eb_ca6b);
    x = (x ^ (x >> 13)).wrapping_mul(0xc2b2_ae35);
    ((x ^ (x >> 16)) & 0xffff) as f32 / 65535.0
}

/// Soft round light: solid in the middle, clear at the edge.
pub fn glow(p: &Painter, c: Pos2, radius: Vec2, color: Color32, alpha: f32) {
    const N: u32 = 28;
    let mut m = Mesh::default();
    let v = |pos, color| Vertex { pos, uv: WHITE_UV, color };
    m.vertices.push(v(c, fade(color, alpha)));
    for ring in [(0.5, 0.36), (1.0, 0.0)] {
        for i in 0..N {
            let a = i as f32 / N as f32 * TAU;
            m.vertices.push(v(c + vec2(a.cos() * radius.x, a.sin() * radius.y) * ring.0, fade(color, alpha * ring.1)));
        }
    }
    for i in 0..N {
        let j = (i + 1) % N;
        m.add_triangle(0, 1 + i, 1 + j);
        m.add_triangle(1 + i, 1 + N + i, 1 + N + j);
        m.add_triangle(1 + i, 1 + N + j, 1 + j);
    }
    p.add(Shape::mesh(m));
}

pub fn gradient(p: &Painter, r: Rect, corners: [Color32; 4]) {
    let mut m = Mesh::default();
    for (pos, color) in [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()].into_iter().zip(corners) {
        m.vertices.push(Vertex { pos, uv: WHITE_UV, color });
    }
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    p.add(Shape::mesh(m));
}

/// Four-pointed star with fine points.
pub fn star(p: &Painter, c: Pos2, r: f32, turn: f32, color: Color32) {
    spark(p, c, r, turn, 0.24, color);
}

/// `core` is how fat the middle is. Small stars need a bigger one to not read as a plus.
pub fn spark(p: &Painter, c: Pos2, r: f32, turn: f32, core: f32, color: Color32) {
    let mut m = Mesh::default();
    m.vertices.push(Vertex { pos: c, uv: WHITE_UV, color });
    // The second ring fades out just past the first, which smooths the edges.
    for (grow, color) in [(0.0, color), (1.0, Color32::TRANSPARENT)] {
        for i in 0..8 {
            let a = turn + i as f32 / 8.0 * TAU;
            let k = if i % 2 == 0 { r + grow } else { r * core + grow };
            m.vertices.push(Vertex { pos: c + vec2(a.sin(), -a.cos()) * k, uv: WHITE_UV, color });
        }
    }
    for i in 0..8 {
        let j = (i + 1) % 8;
        m.add_triangle(0, 1 + i, 1 + j);
        m.add_triangle(1 + i, 9 + i, 9 + j);
        m.add_triangle(1 + i, 9 + j, 1 + j);
    }
    p.add(Shape::mesh(m));
}

/// A key drawn as a small keycap. Returns the space it took.
pub fn keycap(p: &Painter, c: Pos2, text: &str, size: f32, color: Color32) -> Rect {
    let g = p.layout_no_wrap(text.into(), FontId::proportional(size), color);
    let r = Rect::from_center_size(c, vec2((g.size().x + 14.0).max(size + 11.0), size + 9.0));
    p.rect_filled(r.translate(vec2(0.0, 1.5)), 5.0, Color32::from_black_alpha(120));
    p.rect_filled(r, 5.0, Color32::from_rgba_unmultiplied(200, 200, 255, 20));
    p.rect_stroke(r, 5.0, Stroke::new(1.0_f32, fade(color, 0.45)), StrokeKind::Inside);
    p.galley(r.center() - g.size() / 2.0, g, color);
    r
}

pub fn arc(p: &Painter, c: Pos2, r: f32, from: f32, sweep: f32, width: f32, color: Color32) {
    let n = (sweep.abs() * 14.0).ceil().max(2.0) as usize;
    let points = (0..=n).map(|i| {
        let a = from + sweep * i as f32 / n as f32;
        c + vec2(a.cos(), a.sin()) * r
    }).collect();
    p.add(PathShape { points, closed: false, fill: Color32::TRANSPARENT, stroke: PathStroke::new(width, color) });
}

/// The whole animated background, tinted by the selected rod.
pub fn backdrop(p: &Painter, r: Rect, t: f32, accent: Color32, energy: f32) {
    let (a, b, c) = (Color32::from_rgb(7, 7, 20), Color32::from_rgb(13, 9, 34), Color32::from_rgb(4, 5, 14));
    gradient(p, r, [a, b, mix(c, accent, 0.05), c]);

    // Nebula.
    let at = |x: f32, y: f32| pos2(r.left() + x * r.width(), r.top() + y * r.height());
    let drift = |s: f32, k: f32| (t * s + k).sin() * 0.03;
    glow(p, at(0.80 + drift(0.11, 0.0), 0.16 + drift(0.09, 2.0)), vec2(420.0, 290.0), accent, 0.15 + energy * 0.07);
    glow(p, at(0.44 + drift(0.07, 1.0), 0.98 + drift(0.12, 4.0)), vec2(520.0, 250.0), Color32::from_rgb(80, 60, 230), 0.17);
    glow(p, at(0.10 + drift(0.08, 3.0), 0.10), vec2(300.0, 230.0), Color32::from_rgb(200, 60, 170), 0.08);

    // Three depths of stars, drawn as one mesh.
    let mut m = Mesh::default();
    for i in 0..190u32 {
        let depth = 1 + i % 3;
        let x = (hash(i * 3) + t * 0.0016 * depth as f32 * (1.0 + energy)).fract();
        let twinkle = 0.55 + 0.45 * (t * (0.6 + hash(i * 3 + 2) * 1.8) + i as f32).sin();
        let size = 0.45 + 0.42 * depth as f32 * (0.6 + 0.4 * twinkle);
        let tint = if i % 7 == 0 { mix(Color32::WHITE, accent, 0.6) } else { Color32::from_rgb(214, 222, 255) };
        m.add_colored_rect(Rect::from_center_size(at(x, hash(i * 3 + 1)), Vec2::splat(size * 1.7)), fade(tint, 0.18 + 0.6 * twinkle));
    }
    p.add(Shape::mesh(m));
    for i in 0..7u32 {
        let pulse = (t * (0.5 + hash(i + 900) * 0.5) + i as f32 * 1.7).sin().max(0.0);
        star(p, at(hash(i + 700), hash(i + 800)), 2.5 + 5.0 * pulse, 0.0, fade(Color32::WHITE, 0.75 * pulse));
    }

    // A shooting star every few seconds.
    let every = 5.5;
    let (n, k) = ((t / every) as u32, (t % every) / 0.9);
    if k < 1.0 {
        let from = at(0.25 + 0.65 * hash(n + 40), 0.02 + 0.28 * hash(n + 60));
        let dir = vec2(-0.86, 0.42);
        let head = from + dir * 460.0 * k;
        let shine = (k * TAU / 2.0).sin();
        for s in 0..14 {
            let q = s as f32 / 14.0;
            let d = dir * -110.0 * shine;
            p.line_segment([head + d * q, head + d * (q + 0.08)], Stroke::new(2.0 * (1.0 - q), fade(mix(Color32::WHITE, accent, q), shine * (1.0 - q))));
        }
        star(p, head, 6.0 * shine, 0.0, fade(Color32::WHITE, shine));
    }
}

/// The start button: a star with rings and small moons around it. Idle is slow
/// and tinted by the rod. Running turns coral with a steady pulse.
/// `ticks` shows the rod's own mechanic as lit segments: done, out of.
pub fn orb(p: &Painter, c: Pos2, t: f32, accent: Color32, hover: f32, run: f32, press: f32, ticks: Option<(u8, u8)>) {
    let live = mix(accent, STOP, run * 0.85);
    let beat = (t * (1.2 + run * 1.6)).sin() * 0.5 + 0.5;
    let r = 78.0 + hover * 4.0 - press * 5.0;
    glow(p, c, Vec2::splat(r * (2.0 + beat * 0.15 * run)), live, 0.16 + hover * 0.10 + run * (0.10 + 0.10 * beat));
    p.circle_filled(c, r, Color32::from_rgb(12, 11, 30));
    glow(p, c + vec2(0.0, r * 0.25), Vec2::splat(r * 0.95), live, 0.24 + run * (0.16 + 0.12 * beat));
    p.circle_stroke(c, r, Stroke::new(1.5 + run * 1.5, fade(mix(live, Color32::WHITE, 0.3), 0.8 + 0.2 * run)));

    let spin = t * 0.22;
    if let Some((done, all)) = ticks {
        let step = TAU / all as f32;
        let gap = (step * 0.22).min(0.16);
        for i in 0..all {
            let (from, on) = (-TAU / 4.0 + i as f32 * step + gap / 2.0, i < done);
            if on {
                arc(p, c, r + 14.0, from, step - gap, 8.0, fade(accent, 0.22));
            }
            arc(p, c, r + 14.0, from, step - gap, if on { 4.0 } else { 3.0 }, if on { mix(accent, Color32::WHITE, 0.45) } else { fade(accent, 0.2) });
        }
    } else {
        for k in 0..2 {
            arc(p, c, r + 14.0, spin + k as f32 * TAU / 2.0, 1.5, 2.2, fade(live, 0.7));
        }
    }
    for k in 0..2 {
        arc(p, c, r + 27.0, -spin * 1.4 + k as f32 * TAU / 2.0, 2.1, 1.0, fade(live, 0.35));
    }
    for i in 0..3 {
        let a = -spin * 1.4 + i as f32 * TAU / 3.0;
        let q = c + vec2(a.cos(), a.sin()) * (r + 27.0);
        glow(p, q, Vec2::splat(9.0), live, 0.8);
        p.circle_filled(q, 2.2, Color32::WHITE);
    }
    if run > 0.01 {
        let k = (t * 0.5).fract();
        p.circle_stroke(c, r + 30.0 + k * 40.0, Stroke::new(1.5_f32, fade(live, (1.0 - k) * 0.45 * run)));
    }
    let s = c - vec2(0.0, 22.0);
    star(p, s, 24.0 + beat * 2.0 + hover * 3.0, spin, fade(live, 0.55));
    star(p, s, 20.0 + beat * 2.0 + hover * 3.0, 0.0, Color32::WHITE);
}

fn dashed(p: &Painter, r: Rect, color: Color32) {
    let s = Stroke::new(1.0_f32, color);
    let mut x = r.left() + 6.0;
    while x < r.right() - 6.0 {
        let to = (x + 6.0).min(r.right() - 6.0);
        p.hline(x..=to, r.top(), s);
        p.hline(x..=to, r.bottom(), s);
        x += 11.0;
    }
    p.vline(r.left(), r.top() + 6.0..=r.bottom() - 6.0, s);
    p.vline(r.right(), r.top() + 6.0..=r.bottom() - 6.0, s);
}

/// The live reel. `bar` and `fish` are fractions of the track.
pub fn reel(p: &Painter, r: Rect, t: f32, accent: Color32, bar: Option<(f32, f32)>, fish: Option<f32>, seen: f32) {
    let round = r.height() / 2.0;
    p.rect_filled(r, round, Color32::from_rgba_unmultiplied(6, 6, 18, 220));
    let x = |v: f32| r.left() + v * r.width();
    // At rest: tenths, a centre notch and the ghost of a bar.
    let rest = 1.0 - seen;
    if rest > 0.01 {
        let ghost = Rect::from_center_size(r.center(), vec2(r.width() * 0.3, r.height() - 8.0));
        p.rect_filled(ghost, 8.0, fade(accent, 0.09 * rest));
        dashed(p, ghost, fade(accent, 0.35 * rest));
    }
    for i in 1..10 {
        let (q, h) = (x(i as f32 / 10.0), if i == 5 { 9.0 } else { 4.0 });
        let ink = Stroke::new(1.0_f32, fade(Color32::WHITE, if i == 5 { 0.4 } else { 0.16 }));
        p.vline(q, r.top() + 3.0..=r.top() + 3.0 + h, ink);
        p.vline(q, r.bottom() - 3.0 - h..=r.bottom() - 3.0, ink);
    }
    let k = (t * 0.22).fract() * 1.4 - 0.2;
    glow(&p.with_clip_rect(r), pos2(x(k), r.center().y), vec2(120.0, r.height()), accent, 0.20 * (1.0 - seen));
    if let Some((a, b)) = bar {
        let q = Rect::from_x_y_ranges(x(a)..=x(b), r.y_range()).shrink2(vec2(0.0, 4.0));
        glow(p, q.center(), vec2(q.width() * 0.75, r.height() * 1.5), accent, 0.38 * seen);
        p.rect_filled(q, 8.0, fade(mix(accent, Color32::WHITE, 0.12), 0.80 * seen));
        p.rect_stroke(q, 8.0, Stroke::new(1.2_f32, fade(Color32::WHITE, 0.6 * seen)), StrokeKind::Inside);
    }
    if let Some(f) = fish {
        let c = pos2(x(f), r.center().y);
        glow(p, c, Vec2::splat(30.0), Color32::WHITE, 0.5 * seen);
        star(p, c, 17.0, 0.0, fade(Color32::WHITE, seen));
    }
    p.rect_stroke(r, round, Stroke::new(1.0_f32, fade(accent, 0.12 + 0.25 * seen)), StrokeKind::Inside);
}
