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

/// A filled shape between a wavy top edge and the bottom of a rounded card.
fn swell(p: &Painter, r: Rect, round: f32, top: impl Fn(f32) -> f32, a: Color32, b: Color32) {
    const N: u32 = 48;
    let mut m = Mesh::default();
    for i in 0..=N {
        let x = r.left() + r.width() * i as f32 / N as f32;
        let side = (round - (x - r.left()).min(r.right() - x)).max(0.0);
        let floor = r.bottom() - round + (round * round - side * side).max(0.0).sqrt();
        m.vertices.push(Vertex { pos: pos2(x, top(x).min(floor)), uv: WHITE_UV, color: a });
        m.vertices.push(Vertex { pos: pos2(x, floor), uv: WHITE_UV, color: b });
        if i < N {
            m.add_triangle(i * 2, i * 2 + 1, i * 2 + 2);
            m.add_triangle(i * 2 + 1, i * 2 + 3, i * 2 + 2);
        }
    }
    p.add(Shape::mesh(m));
}

/// The top of one row of waves. Rows go far to near.
fn crest(x: f32, t: f32, level: f32, size: f32, row: usize) -> f32 {
    let k = row as f32;
    level + k * 30.0 + (x * (0.021 - k * 0.003) + t * (0.7 + k * 0.25) + k * 2.0).sin() * size * (0.6 + k * 0.3) + (x * 0.047 - t * 0.9).sin() * size * 0.3
}

/// One row of waves with a lit crest and short glints on its face.
fn sea(p: &Painter, r: Rect, t: f32, level: f32, size: f32, color: Color32, row: usize) {
    let k = row as f32;
    let deep = Color32::from_rgb(8, 9, 28);
    swell(p, r, 20.0, |x| crest(x, t, level, size, row), mix(deep, color, 0.62 - k * 0.17), mix(deep, color, 0.12));
    let edge = |from: f32, to: f32, dy: f32| -> Vec<Pos2> {
        let n = ((to - from) / 7.0).ceil().max(2.0) as usize;
        (0..=n).map(|i| from + (to - from) * i as f32 / n as f32).map(|x| pos2(x, crest(x, t, level, size, row) + dy)).collect()
    };
    let light = mix(color, Color32::WHITE, 0.45);
    p.add(Shape::line(edge(r.left() + 1.0, r.right() - 1.0, 0.0), Stroke::new(1.6_f32, fade(light, 0.55 - k * 0.12))));
    for i in 0..11u32 {
        let id = i + 40 * row as u32;
        let w = 12.0 + 26.0 * hash(id + 300);
        let x = r.left() + 14.0 + (hash(id + 200) + t * 0.006 * (1.0 + k)).fract() * (r.width() - 28.0 - w);
        let shine = (t * (0.5 + hash(id + 500)) + id as f32).sin() * 0.5 + 0.5;
        p.add(Shape::line(edge(x, x + w, 7.0 + 20.0 * hash(id + 400)), Stroke::new(1.3_f32, fade(light, (0.06 + 0.26 * shine) * (1.0 - k * 0.2)))));
    }
}

/// The night or dusk above the water: a gradient that keeps the card's round top, then stars.
fn heavens(p: &Painter, r: Rect, t: f32, level: f32, top: Color32, low: Color32, stars: u32) {
    let body = Rect::from_min_max(pos2(r.left() + 1.0, r.top() + 20.0), pos2(r.right() - 1.0, level + 14.0));
    p.rect_filled(Rect::from_min_max(r.min, pos2(r.right(), r.top() + 40.0)), 20.0, top);
    gradient(p, body, [top, top, low, low]);
    for i in 0..stars {
        let (x, y) = (hash(i * 5 + 11), hash(i * 5 + 12));
        let c = pos2(r.left() + 14.0 + x * (r.width() - 28.0), r.top() + 12.0 + y * y * (level - r.top() - 40.0));
        let tw = (t * (0.5 + hash(i * 5 + 13) * 1.4) + i as f32).sin() * 0.5 + 0.5;
        if i % 6 == 0 {
            spark(p, c, 2.2 + 1.8 * tw, 0.0, 0.3, fade(Color32::WHITE, 0.35 + 0.5 * tw));
        } else {
            p.circle_filled(c, 0.7 + 0.4 * hash(i * 5 + 14), fade(Color32::WHITE, 0.25 + 0.5 * tw));
        }
    }
}

/// A long flat cloud made of soft ovals. It drifts and stays inside the card.
fn cloud(p: &Painter, c: Pos2, w: f32, color: Color32, alpha: f32) {
    for (x, y, k) in [(-0.34, 2.0, 0.34), (-0.08, -3.0, 0.42), (0.20, 1.0, 0.38), (0.40, 4.0, 0.24)] {
        glow(p, c + vec2(x * w, y), vec2(w * k, 11.0), color, alpha);
    }
}

/// Far hills or islands that stand on the water line.
fn ridge(p: &Painter, r: Rect, level: f32, top: impl Fn(f32) -> f32, color: Color32, foot: Color32) {
    const N: u32 = 60;
    let mut m = Mesh::default();
    let mut line = vec![];
    for i in 0..=N {
        let k = i as f32 / N as f32;
        let x = r.left() + 1.0 + k * (r.width() - 2.0);
        let y = level + 12.0 - top(k).max(0.0);
        line.push(pos2(x, y));
        m.vertices.push(Vertex { pos: pos2(x, y), uv: WHITE_UV, color });
        m.vertices.push(Vertex { pos: pos2(x, level + 14.0), uv: WHITE_UV, color: foot });
        if i < N {
            m.add_triangle(i * 2, i * 2 + 1, i * 2 + 2);
            m.add_triangle(i * 2 + 1, i * 2 + 3, i * 2 + 2);
        }
    }
    p.add(Shape::mesh(m));
    p.add(Shape::line(line, Stroke::new(1.0_f32, color)));
}

/// A broken column of light on the water under the moon or sun.
fn shimmer(p: &Painter, x: f32, top: f32, t: f32, width: f32, color: Color32) {
    for i in 0..13u32 {
        let k = i as f32 / 13.0;
        let w = width * (0.45 + 0.75 * k) * (0.55 + 0.45 * (t * 1.6 + i as f32 * 1.9).sin());
        let c = pos2(x + (t * 0.9 + i as f32 * 2.3).sin() * 5.0, top + 5.0 + i as f32 * 7.0);
        p.line_segment([c - vec2(w / 2.0, 0.0), c + vec2(w / 2.0, 0.0)], Stroke::new(2.4_f32, fade(color, 0.62 * (1.0 - k))));
    }
}

/// Fisch: a quiet lake at night, a rod, a bobber that dips and a fish below it.
pub fn lake(p: &Painter, r: Rect, t: f32, color: Color32, lift: f32) {
    let p = &p.with_clip_rect(r);
    let level = r.top() + r.height() * 0.50;
    let night = Color32::from_rgb(17, 14, 40);
    heavens(p, r, t, level, night, mix(night, color, 0.50), 46);

    let moon = pos2(r.left() + r.width() * 0.27, r.top() + 86.0);
    let pale = mix(color, Color32::WHITE, 0.84);
    glow(p, moon, Vec2::splat(120.0 + lift * 20.0), color, 0.55);
    p.circle_filled(moon, 27.0, pale);
    for (x, y, q) in [(-9.0, -7.0, 6.5), (8.0, 3.0, 4.6), (-4.0, 11.0, 3.6), (11.0, -11.0, 3.0), (-16.0, 5.0, 2.6)] {
        p.circle_filled(moon + vec2(x, y), q, mix(pale, color, 0.34));
        p.circle_filled(moon + vec2(x + 0.9, y + 0.9), q * 0.78, mix(pale, color, 0.20));
    }
    let drift = (t * 0.07).sin() * 16.0;
    cloud(p, moon + vec2(30.0 + drift, 20.0), 120.0, mix(color, Color32::WHITE, 0.35), 0.30);
    cloud(p, pos2(r.left() + r.width() * 0.62 - drift, r.top() + 104.0), 130.0, color, 0.26);

    let (far, near) = (mix(night, color, 0.44), mix(night, color, 0.25));
    ridge(p, r, level, |k| 30.0 + 20.0 * (k * 5.0 + 0.6).sin() + 9.0 * (k * 11.0).sin(), far, mix(night, color, 0.56));
    ridge(p, r, level, |k| 19.0 + 12.0 * (k * 6.4 + 2.4).sin(), near, mix(night, color, 0.36));
    // Pines along the near shore, each three stacked tiers.
    for i in 0..17u32 {
        let k = (i as f32 + 0.2 + 0.6 * hash(i + 610)) / 17.0;
        let h = 17.0 + 17.0 * hash(i + 620);
        let foot = pos2(r.left() + 8.0 + k * (r.width() - 16.0), level + 9.0 - (17.0 + 12.0 * (k * 6.4 + 2.4).sin()) + 4.0);
        let sway = (t * 0.8 + i as f32).sin() * 0.7;
        for (y, w, q) in [(0.0, 0.30, 0.52), (0.28, 0.24, 0.46), (0.56, 0.17, 0.44)] {
            let at = foot - vec2(0.0, h * y);
            p.add(Shape::convex_polygon(vec![at - vec2(h * w, 0.0), at + vec2(sway * (y + q), -h * q), at + vec2(h * w, 0.0)], mix(night, color, 0.15 + 0.05 * y), Stroke::NONE));
        }
    }
    // A cabin with its light on.
    let hut = pos2(r.left() + r.width() * 0.80, level - 12.0);
    let wall = Color32::from_rgb(38, 28, 54);
    p.rect_filled(Rect::from_center_size(hut, vec2(25.0, 14.0)), 1.0, wall);
    p.add(Shape::convex_polygon(vec![hut + vec2(-16.0, -6.0), hut + vec2(0.0, -17.0), hut + vec2(16.0, -6.0)], Color32::from_rgb(25, 18, 40), Stroke::NONE));
    let lamp = Color32::from_rgb(255, 205, 120);
    glow(p, hut + vec2(3.0, 0.0), Vec2::splat(22.0), lamp, 0.42);
    p.rect_filled(Rect::from_center_size(hut + vec2(3.0, 0.0), vec2(6.0, 6.0)), 1.0, lamp);

    sea(p, r, t, level, 4.0, color, 0);
    shimmer(p, moon.x, level + 4.0, t, 46.0, pale);
    shimmer(p, hut.x + 3.0, level + 4.0, t + 3.0, 9.0, fade(lamp, 0.6));

    // A fish circles under the bobber.
    let dip = ((t * 0.8).sin() * 0.5 + 0.5).powi(12) * 9.0;
    let b = pos2(r.left() + r.width() * 0.60, level + 20.0 + (t * 1.3).sin() * 2.5 + dip);
    for k in 0..3 {
        let q = (t * 0.35 + k as f32 / 3.0).fract();
        let ring: Vec<Pos2> = (0..=36).map(|i| i as f32 / 36.0 * TAU).map(|a| b + vec2(a.cos() * (10.0 + q * 62.0), a.sin() * (3.0 + q * 15.0) + 5.0)).collect();
        p.add(Shape::line(ring, Stroke::new(1.3_f32, fade(Color32::WHITE, (1.0 - q) * 0.45))));
    }

    // The rod reaches in from the right: blank, guides, reel and grip.
    let bend = vec2(0.0, dip * 0.8);
    let tip = pos2(r.right() - 76.0, r.top() + 40.0) + bend;
    let butt = pos2(r.right() - 2.0, r.top() + 176.0);
    let rod = |k: f32| butt + (tip - butt) * k + vec2(20.0, -6.0) * (k * (1.0 - k) * 2.0);
    for i in 0..18 {
        let (a, z) = (i as f32 / 18.0, (i + 1) as f32 / 18.0);
        let (w, tone) = (6.4 - 4.8 * a, if a < 0.24 { Color32::from_rgb(190, 146, 104) } else { Color32::from_rgb(134, 86, 74) });
        p.line_segment([rod(a), rod(z)], Stroke::new(w, tone));
        p.line_segment([rod(a) - vec2(w * 0.25, 0.0), rod(z) - vec2(w * 0.25, 0.0)], Stroke::new(w * 0.25, fade(Color32::WHITE, 0.35)));
    }
    let reel = rod(0.30) + vec2(-10.0, 5.0);
    p.line_segment([rod(0.30), reel], Stroke::new(3.0_f32, Color32::from_rgb(96, 92, 120)));
    p.circle_filled(reel, 9.0, Color32::from_rgb(62, 58, 88));
    p.circle_stroke(reel, 9.0, Stroke::new(1.5_f32, Color32::from_rgb(176, 172, 208)));
    p.circle_filled(reel, 3.0, Color32::from_rgb(210, 206, 236));
    let turn = t * 0.8;
    let knob = reel + vec2(turn.cos(), turn.sin()) * 12.0;
    p.line_segment([reel, knob], Stroke::new(2.0_f32, Color32::from_rgb(176, 172, 208)));
    p.circle_filled(knob, 2.8, color);
    let thread = Stroke::new(1.2_f32, fade(Color32::WHITE, 0.65));
    let mut last = reel;
    for k in [0.46, 0.64, 0.82, 1.0] {
        let eye = rod(k) + vec2(-4.5, 2.0) * (1.25 - k * 0.75);
        p.line_segment([last, eye], Stroke::new(1.0_f32, fade(Color32::WHITE, 0.45)));
        p.circle_stroke(eye, 3.4 - 1.8 * k, Stroke::new(1.3_f32, Color32::from_rgb(214, 210, 236)));
        last = eye;
    }
    let line = (0..=20).map(|i| i as f32 / 20.0).map(|k| last + (b - last) * k + vec2(0.0, (k * (1.0 - k)) * (70.0 - dip * 5.0))).collect();
    p.add(Shape::line(line, thread));

    glow(p, b, Vec2::splat(34.0), Color32::WHITE, 0.38);
    star(p, b, 15.0 + lift * 2.0, 0.0, Color32::WHITE);
    sea(p, r, t, level + 12.0, 4.0, color, 1);
    shimmer(p, moon.x, level + 46.0, t + 5.0, 58.0, fade(pale, 0.5));
    let swim = t * 0.45;
    let (f, way) = (b + vec2(swim.cos() * 58.0, 40.0 + swim.sin() * 7.0), if swim.sin() > 0.0 { -1.0 } else { 1.0 });
    let shade = Color32::from_rgba_unmultiplied(12, 9, 34, 150);
    let wag = (t * 5.0).sin() * 3.0;
    let body: Vec<Pos2> = (0..20).map(|i| i as f32 / 20.0 * TAU).map(|a| f + vec2(a.cos() * 19.0 * way, a.sin() * 6.5)).collect();
    p.add(Shape::convex_polygon(body, shade, Stroke::NONE));
    p.add(Shape::convex_polygon(vec![f + vec2(-16.0 * way, 0.0), f + vec2(-29.0 * way, -7.0 + wag), f + vec2(-29.0 * way, 7.0 + wag)], shade, Stroke::NONE));
    sea(p, r, t, level + 30.0, 5.0, color, 2);

    // Reeds in the near corner.
    for i in 0..8u32 {
        let x = r.left() + 14.0 + i as f32 * 8.0 + 4.0 * hash(i + 720);
        let (h, foot) = (44.0 + 38.0 * hash(i + 730), crest(x, t, level + 30.0, 5.0, 2) + 12.0);
        let lean = (t * 0.9 + i as f32 * 0.7).sin() * 4.0 + (hash(i + 740) - 0.4) * 12.0;
        let (mid, top) = (pos2(x + lean * 0.35, foot - h * 0.55), pos2(x + lean, foot - h));
        let stem = mix(night, color, 0.10);
        p.add(Shape::line(vec![pos2(x, foot), mid, top], Stroke::new(2.2_f32, stem)));
        p.line_segment([pos2(x - 6.0, foot), pos2(x + 6.0, foot)], Stroke::new(1.4_f32, fade(mix(color, Color32::WHITE, 0.45), 0.4)));
        if i % 2 == 0 {
            p.line_segment([top + vec2(0.0, 2.0), top + vec2(-lean * 0.12, 15.0)], Stroke::new(5.0_f32, Color32::from_rgb(70, 44, 58)));
        }
    }
    // Fireflies.
    for i in 0..6u32 {
        let a = t * (0.25 + 0.2 * hash(i + 810)) + i as f32 * 2.0;
        let c = pos2(r.left() + 30.0 + hash(i + 820) * 130.0 + a.sin() * 12.0, level + 20.0 + hash(i + 830) * 60.0 + (a * 1.4).cos() * 9.0);
        let on = (t * 1.1 + i as f32 * 1.7).sin().max(0.0);
        glow(p, c, Vec2::splat(9.0), lamp, 0.7 * on);
        p.circle_filled(c, 1.2, fade(lamp, on));
    }
}

/// RELL Seas: a two-masted ship riding bigger waves past islands at sunset.
pub fn voyage(p: &Painter, r: Rect, t: f32, color: Color32, lift: f32) {
    let p = &p.with_clip_rect(r);
    let level = r.top() + r.height() * 0.50;
    let dusk = Color32::from_rgb(16, 24, 54);
    heavens(p, r, t, level, dusk, Color32::from_rgb(146, 84, 98), 30);

    let sun = pos2(r.left() + r.width() * 0.72, r.top() + r.height() * 0.40);
    glow(p, sun, Vec2::splat(165.0 + lift * 20.0), Color32::from_rgb(255, 140, 100), 0.60);
    glow(p, sun, Vec2::splat(74.0), Color32::from_rgb(255, 200, 140), 0.55);
    p.circle_filled(sun, 36.0, Color32::from_rgb(255, 208, 170));
    p.circle_filled(sun, 30.0, Color32::from_rgb(255, 220, 184));
    let drift = (t * 0.06).sin() * 18.0;
    let (rose, mauve) = (Color32::from_rgb(255, 168, 140), Color32::from_rgb(170, 110, 140));
    cloud(p, pos2(r.left() + r.width() * 0.66 + drift, r.top() + 98.0), 170.0, rose, 0.32);
    cloud(p, pos2(r.left() + r.width() * 0.22 - drift, r.top() + 84.0), 130.0, mauve, 0.34);
    cloud(p, sun + vec2(-drift * 0.8, 16.0), 130.0, mauve, 0.40);

    // Islands: one far, one with cliffs, palms and a lighthouse.
    ridge(p, r, level, |k| 46.0 * (-((k - 0.90) / 0.11).powi(2)).exp() + 27.0 * (-((k - 0.70) / 0.10).powi(2)).exp() - 3.0, Color32::from_rgb(112, 70, 98), Color32::from_rgb(150, 92, 108));
    ridge(p, r, level, |k| 45.0 * (-((k - 0.09) / 0.085).powi(4)).exp() + 3.0 * (k * 90.0).sin() * (-((k - 0.09) / 0.07).powi(4)).exp() - 3.0, Color32::from_rgb(52, 44, 76), Color32::from_rgb(86, 62, 92));
    let rock = pos2(r.left() + r.width() * 0.075, level - 30.0);
    p.add(Shape::convex_polygon(vec![rock + vec2(-5.5, 2.0), rock + vec2(-3.6, -31.0), rock + vec2(3.6, -31.0), rock + vec2(5.5, 2.0)], Color32::from_rgb(226, 206, 204), Stroke::NONE));
    for y in [-8.0, -21.0] {
        p.line_segment([rock + vec2(-4.6, y), rock + vec2(4.6, y)], Stroke::new(5.0_f32, Color32::from_rgb(190, 78, 82)));
    }
    let lamp = rock - vec2(0.0, 35.0);
    let beam = (t * 0.7).sin() * 0.5 + 0.5;
    glow(p, lamp, Vec2::splat(18.0 + 16.0 * beam), Color32::from_rgb(255, 226, 150), 0.35 + 0.5 * beam);
    p.rect_filled(Rect::from_center_size(lamp, vec2(6.0, 7.0)), 1.0, Color32::from_rgb(255, 232, 170));
    p.add(Shape::convex_polygon(vec![lamp + vec2(-5.5, -3.0), lamp + vec2(0.0, -9.0), lamp + vec2(5.5, -3.0)], Color32::from_rgb(120, 48, 62), Stroke::NONE));
    for (x, h) in [(21.0, 21.0), (32.0, 27.0)] {
        let (foot, leaf) = (rock + vec2(x, 2.0), Color32::from_rgb(38, 34, 60));
        let top = foot + vec2(5.0 + (t * 0.9 + x).sin(), -h);
        p.add(Shape::line(vec![foot, foot + vec2(1.0, -h * 0.5), top], Stroke::new(2.2_f32, leaf)));
        for a in [-2.9_f32, -2.3, -0.9, -0.3, 0.3, 2.8] {
            let end = top + vec2(a.cos() * 11.0, a.sin() * 7.0 + 3.0);
            p.add(Shape::line(vec![top, top + vec2(a.cos() * 6.0, a.sin() * 6.0 - 1.0), end], Stroke::new(2.0_f32, leaf)));
        }
    }
    for i in 0..4u32 {
        let c = pos2(r.left() + r.width() * (0.52 + 0.10 * i as f32) + (t * 0.3 + i as f32).sin() * 12.0, r.top() + 58.0 + 17.0 * hash(i + 910) + (t * 0.5 + i as f32 * 2.0).sin() * 5.0);
        let (w, flap) = (6.0 + 2.0 * hash(i + 920), (t * 4.0 + i as f32 * 1.3).sin() * 2.6);
        p.add(Shape::line(vec![c + vec2(-w, -flap), c + vec2(-w * 0.45, -2.6 - flap * 0.3), c, c + vec2(w * 0.45, -2.6 - flap * 0.3), c + vec2(w, -flap)], Stroke::new(1.5_f32, Color32::from_rgb(240, 222, 226))));
    }

    sea(p, r, t, level, 7.0, color, 0);
    shimmer(p, sun.x, level + 6.0, t, 62.0, Color32::from_rgb(255, 190, 140));

    let (roll, c) = ((t * 0.9).sin() * 0.055, pos2(r.left() + r.width() * 0.42, level + 24.0 + (t * 1.1).sin() * 5.0));
    let at = |x: f32, y: f32| c + vec2(x * roll.cos() - y * roll.sin(), x * roll.sin() + y * roll.cos());
    let fill = |points: &[(f32, f32)], color: Color32| {
        p.add(Shape::convex_polygon(points.iter().map(|q| at(q.0, q.1)).collect(), color, Stroke::NONE));
    };
    let path = |points: &[(f32, f32)], w: f32, color: Color32| {
        p.add(Shape::line(points.iter().map(|q| at(q.0, q.1)).collect(), Stroke::new(w, color)));
    };
    let (wood, dark, trim) = (Color32::from_rgb(112, 62, 58), Color32::from_rgb(58, 32, 46), Color32::from_rgb(224, 170, 96));
    let (rope, plank) = (Color32::from_rgba_unmultiplied(40, 26, 42, 215), Color32::from_rgba_unmultiplied(44, 22, 34, 150));
    let (cloth, shade) = (Color32::from_rgb(246, 234, 222), Color32::from_rgb(210, 184, 192));
    // Standing rigging behind the sails.
    for (a, z) in [((22.0, -122.0), (104.0, -30.0)), ((22.0, -96.0), (86.0, -19.0)), ((-32.0, -102.0), (-72.0, -24.0)), ((22.0, -122.0), (-32.0, -102.0)), ((-32.0, -102.0), (-4.0, -8.0)), ((22.0, -122.0), (52.0, -10.0))] {
        path(&[a, z], 1.0, rope);
    }
    path(&[(66.0, -8.0), (106.0, -31.0)], 3.4, dark);
    for (x, h) in [(-32.0, 106.0), (22.0, 126.0)] {
        path(&[(x, 0.0), (x, -h)], 4.0, dark);
        path(&[(x - 1.0, 0.0), (x - 1.0, -h)], 1.2, Color32::from_rgb(128, 78, 74));
    }
    let puff = 6.0 + (t * 1.7).sin() * 2.0;
    // Jibs to the bowsprit.
    fill(&[(28.0, -108.0), (99.0, -31.0), (58.0, -24.0)], shade);
    fill(&[(31.0, -101.0), (99.0, -31.0), (66.0, -28.0)], cloth);
    for (x, top, low, w) in [(-32.0, -96.0, -58.0, 20.0), (-32.0, -54.0, -16.0, 26.0), (22.0, -114.0, -70.0, 24.0), (22.0, -66.0, -18.0, 31.0)] {
        let mid = (top + low) / 2.0;
        fill(&[(x - w * 0.8, top), (x + w * 0.8, top), (x + w + puff, mid), (x + w, low), (x - w, low), (x - w + puff, mid)], cloth);
        fill(&[(x - w * 0.8, top), (x - w * 0.25, top), (x - w * 0.25 + puff, mid), (x - w * 0.35, low), (x - w, low), (x - w + puff, mid)], shade);
        // Seams, a reef band with its ties, and a soft foot.
        for k in [0.1, 0.52] {
            path(&[(x + w * k, top), (x + w * k * 1.2 + puff, mid), (x + w * k * 1.2, low)], 0.9, Color32::from_rgba_unmultiplied(150, 116, 130, 120));
        }
        let reef = top + (low - top) * 0.27;
        path(&[(x - w * 0.84 + puff * 0.5, reef), (x + w * 0.84 + puff * 0.5, reef)], 1.0, Color32::from_rgba_unmultiplied(150, 116, 130, 170));
        for k in [-0.6, -0.2, 0.2, 0.6] {
            path(&[(x + w * k + puff * 0.5, reef), (x + w * k + puff * 0.5, reef + 5.0)], 1.0, Color32::from_rgba_unmultiplied(150, 116, 130, 170));
        }
        path(&[(x - w * 0.96, top - 1.0), (x + w * 0.96, top - 1.0)], 3.0, dark);
        path(&[(x - w * 1.06, low + 1.0), (x + w * 1.06, low + 1.0)], 2.4, dark);
    }
    // A star on the mainsail, for Starlight.
    star(p, at(22.0 + puff, -42.0), 11.0, roll, color);
    for (x, y) in [(-32.0, -101.0), (22.0, -119.0)] {
        fill(&[(x - 7.0, y - 5.0), (x + 7.0, y - 5.0), (x + 5.0, y + 2.0), (x - 5.0, y + 2.0)], wood);
        path(&[(x - 7.5, y - 5.0), (x + 7.5, y - 5.0)], 1.4, trim);
    }
    // Two-tailed pennants that ripple.
    for (x, y, l, tone) in [(22.0, -137.0, 30.0, color), (-32.0, -115.0, 20.0, Color32::from_rgb(232, 104, 96))] {
        path(&[(x, y + 14.0), (x, y - 2.0)], 2.0, dark);
        let wave = |k: f32| (t * 5.0 - k * 4.0).sin() * 2.4 * k;
        for i in 0..5 {
            let (a, z) = (i as f32 / 5.0, (i + 1) as f32 / 5.0);
            fill(&[(x + l * a, y + wave(a) + 3.0 * a), (x + l * z, y + wave(z) + 3.0 * z), (x + l * z, y + 10.0 + wave(z) - 3.0 * z), (x + l * a, y + 10.0 + wave(a) - 3.0 * a)], tone);
        }
    }

    // Hull: stern castle, planks, gold trim, gun ports and a lantern.
    fill(&[(-78.0, -35.0), (-48.0, -33.0), (-46.0, -8.0), (-70.0, -8.0)], mix(wood, dark, 0.25));
    path(&[(-79.0, -36.0), (-47.0, -34.0)], 2.6, trim);
    for x in [-68.0, -58.0] {
        fill(&[(x - 3.0, -28.0), (x + 3.0, -28.0), (x + 3.0, -20.0), (x - 3.0, -20.0)], Color32::from_rgb(255, 212, 130));
        path(&[(x, -28.0), (x, -20.0)], 1.0, dark);
    }
    fill(&[(-74.0, -16.0), (-46.0, -7.0), (76.0, -11.0), (54.0, 28.0), (-58.0, 28.0)], wood);
    fill(&[(-64.5, 9.0), (64.5, 7.0), (54.0, 28.0), (-58.0, 28.0)], dark);
    for (y, a, z) in [(-2.5, -69.0, 70.0), (3.0, -66.5, 67.0), (14.0, -62.0, 60.0), (20.0, -60.0, 57.0)] {
        path(&[(a, y), (z, y - 2.0)], 1.0, plank);
    }
    for i in 0..9 {
        let x = -58.0 + i as f32 * 14.0;
        let y = if i % 2 == 0 { -2.5 } else { 3.0 };
        path(&[(x, y), (x, y + 5.5)], 1.0, plank);
    }
    path(&[(-64.5, 9.0), (64.5, 7.0)], 2.2, trim);
    // Deck rail.
    for i in 0..10 {
        let x = -43.0 + i as f32 * 12.2;
        let y = -7.2 - (x + 46.0) * 0.033;
        path(&[(x, y), (x, y - 7.0)], 1.5, dark);
    }
    path(&[(-45.0, -14.0), (74.0, -18.5)], 2.2, trim);
    for x in [-40.0, -16.0, 8.0, 32.0] {
        fill(&[(x - 4.5, -1.5), (x + 4.5, -1.8), (x + 4.5, 5.6), (x - 4.5, 5.9)], dark);
        p.circle_filled(at(x, 2.0), 2.5, Color32::from_rgb(255, 205, 120));
        glow(p, at(x, 2.0), Vec2::splat(8.0), Color32::from_rgb(255, 190, 100), 0.5);
    }
    let stern = at(-82.0, -43.0);
    path(&[(-77.0, -35.0), (-82.0, -39.0)], 1.8, dark);
    glow(p, stern, Vec2::splat(20.0), Color32::from_rgb(255, 196, 110), 0.65 + 0.15 * (t * 6.0).sin());
    p.circle_filled(stern, 3.6, Color32::from_rgb(255, 230, 170));

    sea(p, r, t, level + 12.0, 8.0, color, 1);
    shimmer(p, sun.x, level + 52.0, t + 5.0, 78.0, fade(Color32::from_rgb(255, 190, 140), 0.5));
    // Foam along the hull, spray at the bow and a wake behind.
    let foam = Color32::from_rgb(226, 242, 255);
    for i in 0..26u32 {
        let k = i as f32 / 25.0;
        let x = c.x - 76.0 + k * 150.0;
        let y = crest(x, t, level + 12.0, 8.0, 1) + 1.0 + 2.5 * hash(i + 1010);
        p.circle_filled(pos2(x, y), 1.4 + 2.2 * hash(i + 1000) + (t * 3.0 + i as f32).sin() * 0.6, fade(foam, 0.5));
    }
    for i in 0..12u32 {
        let q = (t * 0.9 + hash(i + 1100)).fract();
        let from = pos2(c.x + 66.0, crest(c.x + 66.0, t, level + 12.0, 8.0, 1));
        let d = vec2(8.0 + 26.0 * hash(i + 1110), -(16.0 + 20.0 * hash(i + 1120)) * 4.0 * q * (1.0 - q));
        p.circle_filled(from + vec2(d.x * q, d.y), 1.8 * (1.0 - q) + 0.5, fade(foam, 0.85 * (1.0 - q)));
    }
    for i in 0..3 {
        let y = 5.0 + i as f32 * 5.0;
        let wake = (0..=8).map(|n| c.x - 74.0 - n as f32 * (7.0 - i as f32)).filter(|x| *x > r.left() + 2.0).map(|x| pos2(x, crest(x, t, level + 12.0, 8.0, 1) + y)).collect();
        p.add(Shape::line(wake, Stroke::new(1.6_f32, fade(foam, 0.34 - 0.08 * i as f32))));
    }
    sea(p, r, t, level + 32.0, 9.0, color, 2);
}
