use crate::{profile::Profile, special::Goal, vision::Detection};

/// Decides whether to hold the mouse (bar right) or release it (bar left).
///
/// Rods accelerate the bar differently, so this measures the acceleration as it
/// plays and starts braking when the stopping distance equals the gap.
pub struct Controller {
    last: Option<(f32, f32, f32)>, // time, bar centre, target
    half: f32,
    fish: Option<f32>,
    v_bar: f32,
    v_target: f32,
    accel: f32,
    push: (f32, f32), // when the current hold/release began, and bar speed then
    hold: bool,
    /// The controls are turned around: holding moves the bar left.
    pub flipped: bool,
    /// The rod is known to turn its controls around, so less proof is needed.
    pub flips: bool,
    /// How much the bar has lately been doing what it's told. Below zero it does the opposite.
    trust: f32,
    /// What `swing` is doing.
    swinging: bool,
    /// Since when, as `push`, before steering had its say.
    swung: (f32, f32),
}

impl Default for Controller {
    fn default() -> Self {
        Self { last: None, half: 0.0, fish: None, v_bar: 0.0, v_target: 0.0, accel: 1.5, push: (0.0, 0.0), hold: false, flipped: false, flips: false, trust: 0.0, swinging: false, swung: (0.0, 0.0) }
    }
}

impl Controller {
    /// Whether the mouse should be down.
    pub fn update(&mut self, now: f32, d: Detection, goal: Option<Goal>, p: &Profile) -> bool {
        self.swung = self.push;
        self.steer(now, d, goal, p);
        self.hold ^ self.flipped
    }

    /// Starts over, for the same reel, with what's known about the controls.
    pub fn again(&self) -> Self {
        Self { flipped: self.flipped, flips: self.flips, ..Self::default() }
    }

    fn turn(&mut self, now: f32) {
        (self.flipped, self.trust, self.push) = (!self.flipped, 0.0, (now, self.v_bar));
    }

    /// For a rod with a meter that fills while the mouse is down and pays when it's let go at
    /// `need` or more: swings the bar under the fish, so that it can be held for longer without
    /// losing the fish. Call it after `update`. None if the fish would get away.
    pub fn swing(&mut self, now: f32, d: Detection, charge: f32, need: f32, p: &Profile) -> Option<bool> {
        let ((l, r), fish) = (d.bar?, d.fish?);
        let margin = (r - l) * 0.1;
        if fish < l + margin * 0.5 || fish > r - margin * 0.5 || self.flipped {
            return None;
        }
        // How far the bar still goes before it turns around.
        let v = self.v_bar - self.v_target;
        let goes = v.abs() * p.lookahead * 0.6 + v * v / (2.0 * self.accel);
        let hold = if self.swinging {
            charge < need && (r > 0.99 || v <= 0.0 || fish - l - margin > goes)
        } else {
            l < 0.01 || (v < 0.0 && r - fish - margin < goes)
        };
        // Steering wanted something else, but that isn't what happened.
        self.push = if hold != self.swinging || l < 0.01 || r > 0.99 { (now, self.v_bar) } else { self.swung };
        (self.swinging, self.hold) = (hold, hold);
        Some(hold)
    }

    fn steer(&mut self, now: f32, d: Detection, goal: Option<Goal>, p: &Profile) {
        self.fish = d.fish.or(self.fish);
        // Bar hidden for a moment: keep doing the same thing.
        let (Some((l, r)), Some(fish)) = (d.bar, self.fish) else { return };
        let (centre, half) = ((l + r) / 2.0, (r - l) / 2.0);
        let wanted = goal.map_or(fish, |g| {
            // As close to the fish as the goal allows, and while there's still
            // time, never so far that the fish leaves the bar.
            let near = fish.clamp(g.at - half * g.slack, g.at + half * g.slack);
            if g.firm { near } else { near.clamp(fish - half * 0.7, fish + half * 0.7) }
        });
        // The bar cannot centre on a fish near the edge, so aim for the wall.
        let target = wanted.clamp(half.min(0.5), (1.0 - half).max(0.5));
        if let Some((t, c0, t0)) = self.last {
            let dt = now - t;
            if dt > 0.25 {
                (self.v_bar, self.v_target) = (0.0, 0.0);
                self.push = (now, 0.0);
            } else if (half - self.half).abs() > 0.02 {
                // The bar popped wider or snapped back: that isn't movement.
                self.push = (now, self.v_bar);
            } else if dt > 0.001 {
                let before = self.v_bar;
                self.v_bar += 0.5 * ((centre - c0) / dt - self.v_bar);
                // After a moment of holding or not, the bar has to speed up that way.
                if now - self.push.0 > 0.1 && l > 0.01 && r < 0.99 {
                    let pull = (self.v_bar - before) / dt / self.accel * if self.hold { 1.0 } else { -1.0 };
                    self.trust = (self.trust * (1.0 - dt / 0.5).max(0.0) + pull.clamp(-1.0, 1.0) * dt).min(0.05);
                    if self.trust < if self.flips { -0.08 } else { -0.14 } {
                        self.turn(now);
                    }
                }
                // A new goal makes the target jump. That isn't movement either.
                if (target - t0).abs() < 0.04 {
                    self.v_target += 0.3 * ((target - t0) / dt - self.v_target);
                }
            }
        }
        self.last = Some((now, centre, target));
        self.half = half;

        let at_wall = l < 0.01 || r > 0.99;
        let held_for = now - self.push.0;
        if at_wall {
            self.push = (now, self.v_bar);
        } else if held_for > 0.15 {
            let gained = (self.v_bar - self.push.1) * if self.hold { 1.0 } else { -1.0 };
            if gained > 0.0 {
                self.accel += 0.1 * ((gained / held_for).clamp(0.2, 10.0) - self.accel);
            }
        }

        let v = self.v_bar - self.v_target;
        let error = target - centre - v * p.lookahead - v * v.abs() / (2.0 * self.accel);
        let hold = if error.abs() < p.deadband { !self.hold } else { error > 0.0 };
        if hold != self.hold {
            self.push = (now, self.v_bar);
        }
        self.hold = hold;
    }
}
