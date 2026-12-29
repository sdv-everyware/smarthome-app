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

//! What moves on the Audience tab as harry draws it (design/audience-patch.js): 200 fixed nodes
//! #audience/light-<i>, each lit by its opacity over a free seat that is always there, the sky and
//! the logo between night and day (dawn.rs), and the points of light that fly from the lights to
//! the ring. All of it is opacity and position: harry keeps its tree and its layout and only draws
//! again (pre_render_cache.rs, the display hash). A list or a variant per seat would build the tree
//! again with every phone.
//!
//! One field of the UI model for all of it (`nested`): hundreds of fields with a customizer each
//! would say the same.

use crate::audience::SEATS;
use crate::dawn::{self, Place, Ring, DAWN, DUSK, POINTS};
use customizations::render_customizations::{NodePositionOverride, RenderCustomization, RenderCustomizations};
use customizations::{Customizer, CustomizerOutput, DesignDocument, DesignDocumentMetadata, DocumentNodeMetadata, UpdatePolicy};
use everyware_ui::design::{Frame, Sizes};
use everyware_ui::Meter;
use everyware_ui_core::follow::Follow;
use everyware_ui_core::tabs::Tabs;
use everyware_ui_core::transitions::{Easing, Transition};
use std::time::{Duration, Instant};

/// A phone's light comes up and goes out this softly.
const JOIN: Transition = Transition { duration: Duration::from_millis(600), easing: Easing::EaseOut, delay: Duration::ZERO };
/// The screen's sky with the light copies of the header and the bottom bar, and the dashboard's own.
const SKY: &str = "#audience/night-sky";
const HEADER: &str = "Home status";
const BAR: &str = "Communication and access";

/// The hall as it should be.
#[derive(Clone, Debug)]
pub struct Now {
    /// Which seats are lit.
    pub lit: [bool; SEATS],
    /// Day or night; None while nobody says: it stays as it is.
    pub day: Option<bool>,
    /// How much of the sky shows, in percent, and the fade to it (`sky`): 0 behind another tab.
    pub sky: Meter,
}

/// The sky of screen `screen`: it lies under the whole panel, header and bar too, so it does not
/// slide with the screen (screens.rs Effect::Slide) but fades for as long as the slide takes, in
/// place, from the one page to the other.
pub fn sky(tabs: &Tabs, screen: usize) -> Meter {
    Meter::new(if tabs.selected == screen { 100.0 } else { 0.0 }, tabs.switch_transition())
}

/// The screen, on its way to what it should be.
#[derive(Clone, Debug, Default)]
pub struct Seats {
    /// None until the house has an audience: nothing is set on any node.
    hall: Option<Box<Hall>>,
    /// The buttons' labels as they are on the screen (`dawning`).
    pub labels: [String; 2],
}

#[derive(Clone, Debug)]
struct Hall {
    places: Places,
    names: Names,
    now: Now,
    lights: Vec<Follow>,
    day: bool,
    dawn: Follow,
    /// Where the dawn is, 0 to 1.
    at: f32,
    sky: Follow,
    /// The seats the points of light leave from: who was there when the dawn began.
    from: Vec<usize>,
    /// The screen shows the hall already: a change moves. What was there before is there at once.
    moves: bool,
}

/// The names of the nodes, made once.
#[derive(Clone, Debug)]
struct Names {
    lights: Vec<String>,
    points: Vec<(String, String)>,
}

/// Where the design has the lights and the ends of the points, by their middles.
#[derive(Clone, Debug, Default)]
pub struct Places {
    lights: Vec<Place>,
    ends: Vec<Place>,
    /// Half the width and height of a point, and of its drop: harry places a node by its corner.
    half: Place,
    half_drop: Place,
}

impl Places {
    /// From the design; without the nodes nothing flies.
    pub fn of(sizes: &Sizes) -> Self {
        let frames = |name: &str, n: usize| (1..=n).map_while(|i| sizes.part("#audience-screen", "state=shown", &format!("#audience/{name}-{i}"))).collect::<Vec<_>>();
        let middle = |f: &Frame| (f.x + f.width / 2.0, f.y + f.height / 2.0);
        let half = |f: &[Frame]| f.first().map_or((0.0, 0.0), |f| (f.width / 2.0, f.height / 2.0));
        let (lights, ends, drops) = (frames("light", SEATS), frames("point", POINTS), frames("drop", 1));
        Places { lights: lights.iter().map(middle).collect(), ends: ends.iter().map(middle).collect(), half: half(&ends), half_drop: half(&drops) }
    }
}

impl Seats {
    /// The hall as it should be. While the screen does not show it stays as it is: a phone that
    /// joins costs the other tabs no frame, and the screen has the hall as it is when it comes.
    pub fn set(&mut self, now: Now, places: impl FnOnce() -> Places) {
        match &mut self.hall {
            Some(hall) if now.sky.target > 0.0 => {
                hall.day = now.day.unwrap_or(hall.day);
                hall.now = now;
            }
            Some(hall) => (hall.now.sky, hall.moves) = (now.sky, false),
            None => {
                let names = Names {
                    lights: (1..=SEATS).map(|i| format!("#audience/light-{i}")).collect(),
                    points: (1..=POINTS).map(|i| (format!("#audience/point-{i}"), format!("#audience/drop-{i}"))).collect(),
                };
                let hall = Hall {
                    places: places(),
                    names,
                    day: now.day.unwrap_or(false),
                    now,
                    lights: vec![Follow::default(); SEATS],
                    dawn: Follow::default(),
                    at: 0.0,
                    sky: Follow::default(),
                    from: Vec::new(),
                    moves: false,
                };
                self.hall = Some(Box::new(hall));
            }
        }
    }

    /// Day or night is on its way. A changed text makes harry walk through the whole screen, which
    /// costs a frame or two, so the texts of the screen wait until the dawn is over (presenter.rs).
    pub fn dawning(&self) -> bool {
        self.hall.as_ref().is_some_and(|hall| hall.dawning())
    }

    /// The house has no audience (any more).
    pub fn clear(&mut self) {
        self.hall = None;
    }

    fn at(&mut self, customizations: &mut RenderCustomizations, now: Instant) -> UpdatePolicy {
        let moving = self.hall.as_mut().is_some_and(|hall| hall.step(customizations, now));
        if moving { UpdatePolicy::NextFrame } else { UpdatePolicy::Finished }
    }
}

impl Hall {
    fn dawning(&self) -> bool {
        self.moves && self.at != if self.day { 1.0 } else { 0.0 }
    }

    /// Sets the frame of `now`; whether something still moves.
    fn step(&mut self, c: &mut RenderCustomizations, now: Instant) -> bool {
        let level = |on: bool| if on { 1.0 } else { 0.0 };
        let (mut moving, dawned) = (false, self.dawning());
        for ((name, lit), light) in self.names.lights.iter().zip(self.now.lit).zip(&mut self.lights) {
            let (opacity, moves) = light.step(level(lit), self.moves.then_some(JOIN), now);
            c.set_opacity(name.as_str(), opacity);
            moving |= moves;
        }

        // the dawn takes its time for the whole way: a night that comes back halfway needs half of it
        let whole = if self.day { DAWN } else { DUSK };
        let way = Transition { duration: whole.mul_f32((level(self.day) - self.at).abs()), easing: Easing::Linear, delay: Duration::ZERO };
        let (at, moves) = self.dawn.step(level(self.day), self.moves.then_some(way), now);
        if !moves {
            self.from = (0..SEATS).filter(|i| self.now.lit[*i]).collect();
        }
        self.at = at;
        moving |= moves;
        for (name, opacity) in dawn::opacities(at) {
            c.set_opacity(name, opacity);
        }
        self.points(c, at);

        // the sky comes and goes with the tab; without it the dashboard's header and bar are there
        let (sky, moves) = self.sky.step(self.now.sky.target / 100.0, self.now.sky.transition, now);
        c.set_opacity(SKY, sky);
        c.set_opacity(HEADER, 1.0 - sky);
        c.set_opacity(BAR, 1.0 - sky * (1.0 - dawn::day_bar(at)));
        self.moves = self.now.sky.target > 0.0;
        // one frame after the dawn for the texts that waited for its end
        moving || moves || (dawned && !self.dawning())
    }

    /// The points of light: from the lights that are on, or from the free seats in an empty hall.
    fn points(&self, c: &mut RenderCustomizations, at: f32) {
        let Places { lights, ends, half, half_drop } = &self.places;
        let Some(ring) = Ring::of(ends).filter(|_| lights.len() == SEATS) else { return };
        for (i, ((point, drop), end)) in self.names.points.iter().zip(ends).enumerate() {
            // spread over the hall: 37 has no factor in common with most numbers of phones
            let seat = if self.from.is_empty() { (i * 37) % SEATS } else { self.from[(i * 37) % self.from.len()] };
            let p = dawn::point(i, at, lights[seat], *end, &ring);
            // the design has them hidden: harry gets the ones that show, not 96 nodes in every frame
            let parts = [(point, p.opacity, half), (drop, p.opacity * p.drop, half_drop)];
            for (node, opacity, half) in parts.into_iter().filter(|(_, opacity, _)| *opacity > 0.0) {
                c.set_opacity(node.as_str(), opacity);
                c.set_node_position_override(node.as_str(), NodePositionOverride::new(Some(p.middle.0 - half.0), Some(p.middle.1 - half.1)));
            }
        }
    }
}

impl DesignDocument for Seats {
    fn apply(&mut self, customizations: &mut RenderCustomizations) -> Vec<UpdatePolicy> {
        vec![self.at(customizations, Instant::now())]
    }
}

impl DesignDocumentMetadata for Seats {
    fn metadata() -> Vec<DocumentNodeMetadata> {
        // the names are made at run time: #audience/light-1 to -200 and what dawn.rs names
        Vec::new()
    }
}

/// The big line: how many lights are online.
#[derive(Clone, Debug, Default)]
pub struct Count {
    pub text: String,
    /// A number the server says now. What it becomes else ("Offline") does not wait.
    pub live: bool,
}

/// While a hall comes in the number changes at every phone, and harry makes its whole display list
/// anew for a changed text, which costs far more than a light. So a number stays this long.
const COUNT_STAYS: Duration = Duration::from_secs(1);

/// The count on its node: at most one number a second, and the last one always gets there.
#[derive(Clone, Debug, Default)]
pub struct CountCustomizer {
    /// What is on the screen, and since when.
    shown: Option<(Count, Instant)>,
}

impl CountCustomizer {
    fn at(&mut self, count: Count, now: Instant) -> CustomizerOutput {
        let text = |count: &Count| RenderCustomization::TextContent(count.text.clone());
        if let Some((shown, since)) = &self.shown {
            if shown.text == count.text {
                return CustomizerOutput::new_finished(text(shown));
            }
            let left = COUNT_STAYS.saturating_sub(now.saturating_duration_since(*since));
            if shown.live && count.live && !left.is_zero() {
                return CustomizerOutput::new_update_in(text(shown), left);
            }
        }
        let output = CustomizerOutput::new_finished(text(&count));
        self.shown = Some((count, now));
        output
    }
}

impl Customizer<Count> for CountCustomizer {
    fn format(&mut self, count: Count) -> CustomizerOutput {
        self.at(count, Instant::now())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use customizations::Customized;

    #[test]
    fn the_count_changes_once_a_second_and_the_last_one_stays() {
        let t = Instant::now();
        let mut line = CountCustomizer::default();
        let mut at = |ms: u64, text: &str, live: bool| {
            let out = line.at(Count { text: text.into(), live }, t + MS(ms));
            let RenderCustomization::TextContent(text) = out.result else { panic!("no text") };
            (text, out.update_policy)
        };
        let done = UpdatePolicy::Finished;
        assert_eq!(at(0, "1", true), ("1".into(), done));
        assert_eq!(at(200, "2", true), ("1".into(), UpdatePolicy::UpdateInMillis(MS(800))));
        assert_eq!(at(900, "7", true), ("1".into(), UpdatePolicy::UpdateInMillis(MS(100))));
        // nothing new comes: harry asks again when the time is over
        assert_eq!(at(1000, "7", true), ("7".into(), done));
        assert_eq!(at(1100, "7", true), ("7".into(), done));
        // an old count is no count: that does not wait, nor does the first number after it
        assert_eq!(at(1200, "Offline", false), ("Offline".into(), done));
        assert_eq!(at(1300, "7", true), ("7".into(), done));
    }

    const MS: fn(u64) -> Duration = Duration::from_millis;
    const WARM: &str = "#audience/warm";
    /// The tab's fade.
    const FADE: Transition = Transition { duration: Duration::from_millis(200), easing: Easing::EaseInOut, delay: Duration::ZERO };

    /// The hall with these seats lit, by day or by night, on the tab that shows or behind another.
    fn hall(seats: &[usize], day: bool, shown: bool) -> Now {
        let mut lit = [false; SEATS];
        seats.iter().for_each(|s| lit[s - 1] = true);
        Now { lit, day: Some(day), sky: Meter::new(if shown { 100.0 } else { 0.0 }, Some(FADE)) }
    }

    /// A design of 200 lights in a row, and a ring left of them.
    fn places() -> Places {
        let around = |i: usize| (i as f32 + 0.5) / POINTS as f32 * std::f32::consts::TAU;
        Places {
            lights: (0..SEATS).map(|i| (700.0 + i as f32, 300.0)).collect(),
            ends: (0..POINTS).map(|i| (300.0 + 100.0 * around(i).cos(), 300.0 + 100.0 * around(i).sin())).collect(),
            half: (20.0, 20.0),
            half_drop: (10.0, 10.0),
        }
    }

    /// The opacity harry gets for a node.
    fn drawn(c: &RenderCustomizations, node: &str) -> f32 {
        c.get(node).and_then(|n| n.get_opacity()).unwrap_or_else(|| panic!("{node} is not set"))
    }

    fn frame(seats: &mut Seats, now: Instant) -> (RenderCustomizations, UpdatePolicy) {
        let mut c = RenderCustomizations::new();
        let policy = seats.at(&mut c, now);
        (c, policy)
    }

    /// Draws until everything is still, as harry does, 20 ms a frame; the last frame and its time.
    fn settle(seats: &mut Seats, mut now: Instant) -> (RenderCustomizations, Instant) {
        for _ in 0..1000 {
            let (c, policy) = frame(seats, now);
            if policy == UpdatePolicy::Finished {
                return (c, now);
            }
            now += MS(20);
        }
        panic!("it never comes to rest");
    }

    #[test]
    fn a_house_without_an_audience_sets_nothing() {
        let mut seats = Seats::default();
        let (c, policy) = frame(&mut seats, Instant::now());
        assert_eq!((c.get_size(), policy), (0, UpdatePolicy::Finished));
        seats.set(hall(&[1], false, true), places);
        assert!(frame(&mut seats, Instant::now()).0.get_size() > SEATS);
        seats.clear();
        assert_eq!(frame(&mut seats, Instant::now()).0.get_size(), 0);
    }

    #[test]
    fn who_is_there_already_is_lit_at_once_and_who_joins_comes_up_softly() {
        let mut seats = Seats::default();
        let t = Instant::now();
        seats.set(hall(&[1], false, true), places);
        let (c, policy) = frame(&mut seats, t);
        assert_eq!((drawn(&c, "#audience/light-1"), drawn(&c, "#audience/light-2"), policy), (1.0, 0.0, UpdatePolicy::Finished));
        seats.set(hall(&[1, 2], false, true), places);
        assert_eq!(frame(&mut seats, t).1, UpdatePolicy::NextFrame);
        let half = drawn(&frame(&mut seats, t + MS(20)).0, "#audience/light-2");
        assert!(half > 0.0 && half < 1.0, "{half}");
        let (c, policy) = frame(&mut seats, t + MS(700));
        assert_eq!((drawn(&c, "#audience/light-2"), policy), (1.0, UpdatePolicy::Finished), "then no more frames");
    }

    #[test]
    fn day_comes_as_a_dawn_and_night_back_the_same_way_in_its_own_time() {
        let mut seats = Seats::default();
        let t = Instant::now();
        seats.set(hall(&[1], false, true), places);
        let night = frame(&mut seats, t).0;
        assert_eq!((drawn(&night, WARM), drawn(&night, "#audience/stars")), (0.0, 1.0));
        seats.set(hall(&[1], true, true), places);
        assert!(drawn(&frame(&mut seats, t).0, "#audience/day") < 0.01, "a dawn, not a switch");
        let (day, end) = settle(&mut seats, t);
        let took = end - t;
        assert!(took >= DAWN && took < DAWN + MS(60), "{took:?}");
        assert_eq!((drawn(&day, WARM), drawn(&day, "#audience/stars"), drawn(&day, "#audience/ring")), (1.0, 0.0, 1.0));
        seats.set(hall(&[1], false, true), places);
        let (back, late) = settle(&mut seats, end);
        assert!(late - end >= DUSK && late - end < DUSK + MS(60), "{:?}", late - end);
        assert!(back == night, "the night is the night it was");
    }

    #[test]
    fn a_dawn_asks_for_a_frame_after_its_end_for_the_texts_that_waited() {
        let mut seats = Seats::default();
        let mut t = Instant::now();
        seats.set(hall(&[1], false, true), places);
        frame(&mut seats, t);
        assert!(!seats.dawning());
        seats.set(hall(&[1], true, true), places);
        assert!(seats.dawning(), "from the frame that sets it off");
        while seats.dawning() {
            assert_eq!(frame(&mut seats, t).1, UpdatePolicy::NextFrame);
            t += MS(20);
        }
        assert_eq!(frame(&mut seats, t).1, UpdatePolicy::Finished);
        // behind another tab nothing dawns
        seats.set(hall(&[1], true, false), places);
        frame(&mut seats, t);
        seats.set(hall(&[1], false, true), places);
        assert!(!seats.dawning(), "the night is there at once when the tab comes");
    }

    #[test]
    fn a_night_that_comes_halfway_through_the_dawn_needs_half_the_time() {
        let mut seats = Seats::default();
        let mut t = Instant::now();
        seats.set(hall(&[1], false, true), places);
        frame(&mut seats, t);
        seats.set(hall(&[1], true, true), places);
        for _ in 0..95 {
            frame(&mut seats, t);
            t += MS(20);
        }
        let halfway = drawn(&frame(&mut seats, t).0, "#audience/dawn");
        seats.set(hall(&[1], false, true), places);
        let turned = drawn(&frame(&mut seats, t).0, "#audience/dawn");
        assert!((halfway - turned).abs() < 0.02, "no jump: {halfway} {turned}");
        let took = settle(&mut seats, t).1 - t;
        assert!(took > DUSK.mul_f32(0.45) && took < DUSK.mul_f32(0.55), "{took:?}");
    }

    #[test]
    fn a_server_that_says_no_mode_leaves_the_day_as_it_is() {
        let mut seats = Seats::default();
        let t = Instant::now();
        seats.set(hall(&[1], true, true), places);
        frame(&mut seats, t);
        seats.set(Now { day: None, ..hall(&[], true, true) }, places);
        assert_eq!(drawn(&settle(&mut seats, t).0, WARM), 1.0);
    }

    #[test]
    fn the_points_leave_the_lights_that_are_on_and_end_in_the_ring() {
        let mut seats = Seats::default();
        let mut t = Instant::now();
        seats.set(hall(&[5, 9], false, true), places);
        frame(&mut seats, t);
        seats.set(hall(&[5, 9], true, true), places);
        let middle = |c: &RenderCustomizations, node: String, half: f32| {
            let place = c.get(&node)?.get_node_position_override().cloned()?;
            Some((place.x()? + half, place.y()? + half))
        };
        let near = |a: Place, b: Place, by: f32| (a.0 - b.0).hypot(a.1 - b.1) < by;
        // where each point is seen first and last
        let mut seen: Vec<Option<(Place, Place)>> = vec![None; POINTS];
        let mut drops = 0;
        let last = loop {
            let (c, policy) = frame(&mut seats, t);
            for (i, seen) in seen.iter_mut().enumerate() {
                let point = middle(&c, format!("#audience/point-{}", i + 1), 20.0);
                if let Some(drop) = middle(&c, format!("#audience/drop-{}", i + 1), 10.0) {
                    assert!(near(drop, point.unwrap(), 0.01), "drop {} flies with its point", i + 1);
                    drops += 1;
                }
                if let Some(at) = point {
                    *seen = Some((seen.map_or(at, |(first, _)| first), at));
                }
            }
            if policy == UpdatePolicy::Finished { break c }
            t += MS(20);
        };
        assert!(drops > POINTS);
        for (i, (seen, end)) in seen.iter().zip(places().ends).enumerate() {
            let (first, last_seen) = seen.expect("every point flies");
            assert!([704.0, 708.0].iter().any(|light| near(first, (*light, 300.0), 8.0)), "point {} starts at {first:?}", i + 1);
            assert!(near(last_seen, end, 0.1), "point {} ends at {last_seen:?}", i + 1);
            assert!(last.get(&format!("#audience/point-{}", i + 1)).is_none(), "the ring is whole by then, and a point that is not there costs nothing");
        }
    }

    #[test]
    fn the_sky_takes_the_header_and_the_bar_over_and_gives_them_back() {
        let mut seats = Seats::default();
        let t = Instant::now();
        let three = |c: &RenderCustomizations| [SKY, HEADER, BAR].map(|n| drawn(c, n));
        seats.set(hall(&[1], false, false), places);
        assert_eq!(three(&frame(&mut seats, t).0), [0.0, 1.0, 1.0], "the other tabs have their own");
        seats.set(hall(&[1], false, true), places);
        frame(&mut seats, t);
        let [sky, header, bar] = three(&frame(&mut seats, t + MS(20)).0);
        assert!(sky > 0.0 && sky < 1.0 && (sky + header - 1.0).abs() < 1e-6 && header == bar, "one fades into the other: {sky} {header} {bar}");
        let (c, t) = settle(&mut seats, t + MS(20));
        assert_eq!(three(&c), [1.0, 0.0, 0.0]);
        // by day the dashboard's own bar is back, on the bright land
        seats.set(hall(&[1], true, true), places);
        let (c, t) = settle(&mut seats, t);
        assert_eq!((three(&c), drawn(&c, "#audience/bar")), ([1.0, 0.0, 1.0], 0.0));
        seats.set(hall(&[1], true, false), places);
        assert_eq!(three(&settle(&mut seats, t).0), [0.0, 1.0, 1.0]);
    }

    #[test]
    fn a_change_of_tab_fades_the_sky_for_as_long_as_the_screens_slide() {
        let mut tabs = Tabs::new(["Overview", "Rooms", "Automations", "Audience"]);
        let mut tap = |i: usize| {
            tabs.on(i, everyware_ui_core::gesture::Gesture::DOWN);
            tabs.on(i, everyware_ui_core::gesture::Gesture::UP);
            sky(&tabs, 3)
        };
        let mut seats = Seats::default();
        let t = Instant::now();
        let mut at = |ms: u64, sky: Meter| {
            seats.set(Now { sky, ..hall(&[1], false, false) }, places);
            drawn(&frame(&mut seats, t + MS(ms)).0, SKY)
        };
        let overview = tap(0);
        assert_eq!(at(0, overview), 0.0);
        let mut last = 0.0;
        // 300 ms a slide (components.json): never a step of more than a third in 30 ms
        for (start, tab) in [(1000, 3), (2000, 1)] {
            let sky = tap(tab);
            let end = if tab == 3 { 1.0 } else { 0.0 };
            for ms in (0..=330).step_by(30) {
                let now = at(start + ms, sky);
                assert!((now - last).abs() < 0.34, "tab {tab}: from {last} to {now} at {ms} ms");
                assert!(ms > 150 || now != end, "tab {tab}: over after {ms} ms");
                last = now;
            }
            assert_eq!(last, end);
        }
    }

    #[test]
    fn a_hall_behind_another_tab_costs_no_frame() {
        let mut seats = Seats::default();
        let t = Instant::now();
        seats.set(hall(&[], false, false), places);
        let before = frame(&mut seats, t).0;
        seats.set(hall(&[1, 2, 3], true, false), places);
        let (after, policy) = frame(&mut seats, t + MS(20));
        assert!(before == after && policy == UpdatePolicy::Finished, "nothing to draw");
        // the tab opens: the hall as it is, without a dawn nobody asked for
        seats.set(hall(&[1, 2, 3], true, true), places);
        let c = frame(&mut seats, t + MS(40)).0;
        assert_eq!((drawn(&c, "#audience/light-3"), drawn(&c, WARM)), (1.0, 1.0));
    }

    /// The panel's own .dcf: SMARTHOME_DCF, else the file beside the test, as Soong installs its data.
    fn design() -> Sizes {
        let beside = std::env::current_exe().unwrap().with_file_name("data").join("smarthome.dcf");
        Sizes::load(std::env::var_os("SMARTHOME_DCF").map_or(beside, Into::into)).expect("the panel's design")
    }

    #[test]
    fn the_light_header_and_bar_have_their_slots_where_the_dashboard_has_them() {
        let design = design();
        for (twin, own) in crate::audience::TWINS {
            let light = design.part("#audience-sky", "state=shown", twin);
            assert!(light.is_some() && light == design.frame(own), "{twin}: {light:?}, {own}: {:?}", design.frame(own));
        }
    }

    #[test]
    fn no_point_flies_over_the_header_the_count_or_the_buttons() {
        let design = design();
        let Places { lights, ends, .. } = Places::of(&design);
        assert_eq!((lights.len(), ends.len()), (SEATS, POINTS));
        let ring = Ring::of(&ends).unwrap();
        let part = |name| design.part("#audience-screen", "state=shown", name).unwrap();
        let (count, morning, night) = (part("#audience/count"), part("#audience/morning"), part("#audience/night"));
        let middle = count.x + count.width / 2.0;
        // how wide the longest count and its line are written, with some air
        let texts = Frame { x: middle - 190.0, width: 380.0, height: morning.y - count.y, ..count };
        let header = design.frame("#home/tabs").unwrap();
        let top = header.y + header.height - design.frame("#audience").unwrap().y;
        const GLOW: f32 = 10.0;
        for (i, end) in ends.iter().enumerate() {
            for (seat, light) in lights.iter().enumerate() {
                for step in 0..=200 {
                    let p = dawn::point(i, step as f32 / 200.0, *light, *end, &ring);
                    let (x, y) = p.middle;
                    let over = |f: &Frame| x > f.x - GLOW && x < f.x + f.width + GLOW && y > f.y - GLOW && y < f.y + f.height + GLOW;
                    let clear = y - GLOW > top && ![&texts, &morning, &night].into_iter().any(over);
                    assert!(p.opacity == 0.0 || clear, "point {} from seat {} at step {step}: {x}, {y}", i + 1, seat + 1);
                }
            }
        }
    }
}
