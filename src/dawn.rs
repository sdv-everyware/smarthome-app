// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! The dawn of the Audience tab as numbers (design/audience-patch.js): `at` goes from 0, night, to
//! 1, day, and back, and everything of the screen has its moment on that way, as on the phones'
//! page of the talk. Good night is the same way back.
//!
//! The module needs neither harry nor the UI library; the nodes are set in seats.rs.

use std::f32::consts::{PI, TAU};
use std::time::Duration;

/// How long the night takes to become day, and the day to become night.
pub const DAWN: Duration = Duration::from_millis(3800);
pub const DUSK: Duration = Duration::from_millis(2800);
/// The points of light that fly to the ring (#audience/point-<i>, 1-based).
pub const POINTS: usize = 48;
/// The frames of the cat's eyes, from shut to open (#audience/eyes-<i>, 1-based).
const EYES: usize = 6;

/// How far a value has come at `at` when its time is from `from` to `to`, softly.
fn part(at: f32, from: f32, to: f32) -> f32 {
    let t = ((at - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The dashboard's own bottom bar comes back by day: it lies on the bright land then, where the
/// night's light ink would not be read. 0 by night. It comes fast, over the night's bar: with both
/// half there the dark and the light ink make one that is hard to read.
pub fn day_bar(at: f32) -> f32 {
    part(at, 0.66, 0.74)
}

/// The opacities of the sky and the logo. A sheet of the sky under one that covers it is not drawn.
pub fn opacities(at: f32) -> impl Iterator<Item = (String, f32)> {
    let (dawn, day) = (part(at, 0.04, 0.5), part(at, 0.42, 0.95));
    let under = |over: f32, own: f32| if over < 1.0 { own } else { 0.0 };
    let still = [
        ("dark", under(dawn, 1.0)),
        ("stars", 1.0 - part(at, 0.0, 0.4)),
        ("dawn", under(day, dawn)),
        ("day", day),
        ("glow", part(at, 0.55, 0.95)),
        ("land-dawn", part(at, 0.1, 0.5)),
        ("land-day", part(at, 0.45, 0.95)),
        ("bar", 1.0 - part(at, 0.74, 0.84)),
        ("warm", part(at, 0.4, 0.9)),
        ("outline", 0.75 * (1.0 - part(at, 0.5, 0.75))),
        ("ring", part(at, 0.7, 0.8)),
    ];
    let (nodes, sleep) = ((0..3).map(|i| 0.6 + 0.03 * i as f32), 0.6 * (1.0 - part(at, 0.0, 0.2)));
    // the eyes open, and blink once
    let open = part(at, 0.8, 0.87) * (1.0 - part(at, 0.9, 0.93) * (1.0 - part(at, 0.94, 0.97)));
    let frame = (open * (EYES - 1) as f32).round() as usize;
    (still.into_iter().map(|(name, opacity)| (name.to_string(), opacity)))
        .chain(nodes.enumerate().map(move |(i, from)| (format!("node-{}", i + 1), part(at, from, from + 0.12))))
        .chain((1..=3).map(move |i| (format!("z-{i}"), sleep)))
        .chain((0..EYES).map(move |i| (format!("eyes-{}", i + 1), if i == frame { 1.0 } else { 0.0 })))
        .map(|(name, opacity)| (format!("#audience/{name}"), opacity))
}

/// A place in the screen's pixels.
pub type Place = (f32, f32);

/// The ring of the logo: its middle and how far its points of light are from it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ring {
    middle: Place,
    radius: f32,
}

impl Ring {
    /// The ring the points come together in, from where they end: they are all around it.
    pub fn of(ends: &[Place]) -> Option<Ring> {
        let first = ends.first()?;
        let n = ends.len() as f32;
        let middle = (ends.iter().map(|p| p.0).sum::<f32>() / n, ends.iter().map(|p| p.1).sum::<f32>() / n);
        Some(Ring { middle, radius: (first.0 - middle.0).hypot(first.1 - middle.1) })
    }

    /// The distance and the angle of a place from the middle.
    fn polar(&self, (x, y): Place) -> (f32, f32) {
        let (dx, dy) = (x - self.middle.0, y - self.middle.1);
        (dx.hypot(dy), dy.atan2(dx))
    }
}

/// A point of light on its way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub middle: Place,
    pub opacity: f32,
    /// How much of it is a drop of the ring's colour already.
    pub drop: f32,
}

/// The point `i` (0-based) at `at`, from the light it leaves to its place `end` in the ring.
///
/// First it goes to the ring's right side, where the lights are, then close around the ring to its
/// place: that way it crosses neither the cat, nor the header over the ring, nor the count below it.
pub fn point(i: usize, at: f32, light: Place, end: Place, ring: &Ring) -> Point {
    const LONG: f32 = 0.42;
    // how far outside the ring it goes around, and how far up and down it may come in
    const OUTSIDE: f32 = 45.0;
    const RIGHT: f32 = 0.5;
    // not one after the other around the ring: 29 has no factor in common with the points
    let from = 0.05 + 0.2 * ((i * 29) % POINTS) as f32 / POINTS as f32;
    let way = ((at - from) / LONG).clamp(0.0, 1.0);
    let (come, around) = (part(way, 0.0, 0.6), part(way, 0.4, 1.0));
    let ((far, angle), (_, last)) = (ring.polar(light), ring.polar(end));
    let gate = angle.clamp(-RIGHT, RIGHT);
    // the shorter way around
    let turn = (last - gate + PI).rem_euclid(TAU) - PI;
    let r = ring.radius + (far - ring.radius - OUTSIDE) * (1.0 - come) + OUTSIDE * (1.0 - around);
    let a = angle + (gate - angle) * come + turn * around;
    let opacity = if at <= from { 0.0 } else { ((at - from) / 0.04).min(1.0) * (1.0 - part(at, 0.8, 0.86)) };
    Point { middle: (ring.middle.0 + r * a.cos(), ring.middle.1 + r * a.sin()), opacity, drop: part(at, from + 0.3, from + 0.44) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(at: f32) -> std::collections::HashMap<String, f32> {
        opacities(at).map(|(name, opacity)| (name.trim_start_matches("#audience/").to_string(), opacity)).collect()
    }

    #[test]
    fn night_and_day_are_whole() {
        let (night, day) = (look(0.0), look(1.0));
        for name in ["dark", "stars", "bar", "eyes-1"] {
            assert_eq!((night[name], day[name]), (1.0, 0.0), "{name}");
        }
        for name in ["day", "glow", "land-dawn", "land-day", "ring", "node-1", "node-2", "node-3", "eyes-6", "warm"] {
            assert_eq!((night[name], day[name]), (0.0, 1.0), "{name}");
        }
        assert!(night["outline"] > 0.0 && night["z-1"] > 0.0 && day["outline"] == 0.0 && day["z-1"] == 0.0);
    }

    #[test]
    fn the_sky_always_has_a_sheet_that_covers_the_screen() {
        for step in 0..=1000 {
            let look = look(step as f32 / 1000.0);
            assert!(look["dark"] == 1.0 || look["dawn"] == 1.0 || look["day"] == 1.0, "a hole at {step}");
        }
        assert_eq!((look(0.6)["dark"], look(0.6)["dawn"], look(1.0)["dawn"]), (0.0, 1.0, 0.0), "what is covered is not drawn");
    }

    #[test]
    fn a_bar_can_be_read_all_the_time_but_a_moment() {
        let mut hard = 0;
        for step in 0..=1000 {
            let at = step as f32 / 1000.0;
            assert!(day_bar(at) == 1.0 || look(at)["bar"] == 1.0, "one bar is whole at {at}");
            hard += usize::from((0.2..0.8).contains(&day_bar(at)));
        }
        assert!(hard <= 50, "{hard} of 1000: a fifth of a second of the dawn");
    }

    #[test]
    fn the_eyes_are_one_picture_at_a_time_and_blink_once() {
        let (mut open, mut opened) = (false, 0);
        for step in 0..=1000 {
            let look = look(step as f32 / 1000.0);
            assert_eq!((1..=EYES).map(|i| look[&format!("eyes-{i}")]).sum::<f32>(), 1.0, "at {step}");
            let now = look["eyes-6"] == 1.0;
            opened += usize::from(now && !open);
            open = now;
        }
        assert_eq!(opened, 2, "they open, shut and open again");
    }

    #[test]
    fn the_ring_is_whole_before_its_points_are_gone() {
        for step in 0..=1000 {
            let at = step as f32 / 1000.0;
            let p = point(7, at, (1000.0, 400.0), (400.0, 300.0), &Ring { middle: (300.0, 300.0), radius: 100.0 });
            assert!(at < 0.75 || look(at)["ring"].max(p.opacity) > 0.99, "a gap at {at}");
        }
    }
}
