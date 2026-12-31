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
}

impl Default for Controller {
    fn default() -> Self {
        Self { last: None, half: 0.0, fish: None, v_bar: 0.0, v_target: 0.0, accel: 1.5, push: (0.0, 0.0), hold: false }
    }
}

impl Controller {
    pub fn update(&mut self, now: f32, d: Detection, goal: Option<Goal>, p: &Profile) -> bool {
        self.fish = d.fish.or(self.fish);
        // Bar hidden for a moment: keep doing the same thing.
        let (Some((l, r)), Some(fish)) = (d.bar, self.fish) else { return self.hold };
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
                self.v_bar += 0.5 * ((centre - c0) / dt - self.v_bar);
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
        hold
    }
}
