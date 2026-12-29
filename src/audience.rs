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

//! The Audience tab (design/screens-patch.js #audience): the phones of a talk's audience as
//! lights, from the house's audience bundle (topic audience, through the dashboard bundle:
//! screen_binder.rs). A house without that bundle's configuration has no such tab.
//!
//! The two buttons run the house's scenes Good morning and Good night, as their cards on the
//! Automations tab do; the phones follow the scene, which the audience bundle tells their server.
//!
//! The module needs neither harry nor the binder; the seats' nodes are in seats.rs.

use everyware_catalog::audience::{Audience as Hall, AudienceMode};
use everyware_ui_core::button::{Button, ButtonEvent, ButtonKind};
use everyware_ui_core::gesture::Gesture;
use everyware_ui_core::tabs::Tabs;
use std::time::{Duration, Instant};

/// The seats of the design (#audience/light-<i>, 1-based).
pub const SEATS: usize = 200;
/// The scenes of the buttons, by the automations bundle's ids: they stay when a name changes.
pub const SCENES: [(&str, &str, u32); 2] = [("#audience/morning", "Good morning", 1), ("#audience/night", "Good night", 4)];

/// The slots of the header and the bottom bar in the tab's sky, which has both in light ink
/// (design/audience-patch.js), and the dashboard's slots they stand for.
pub const TWINS: [(&str, &str); 7] = [
    ("#audience/tabs", "#home/tabs"),
    ("#audience/presence", "#status/presence"),
    ("#audience/game", "#status/game"),
    ("#audience/wifi", "#status/wifi"),
    ("#audience/talk", "#intercom/talk"),
    ("#audience/door", "#door/details"),
    ("#audience/settings", "#settings"),
];

/// The node a touch is meant for: a slot of the light copies does what the dashboard's own does.
pub fn meant(node: String) -> String {
    let own = TWINS.iter().find_map(|(twin, own)| {
        let rest = node.strip_prefix(twin).filter(|rest| rest.is_empty() || rest.starts_with('/'))?;
        Some(format!("{own}{rest}"))
    });
    own.unwrap_or(node)
}

/// The header's tabs with these labels: the chosen tab stays, the first one takes the place of a
/// chosen one that is gone.
pub fn set_labels(tabs: &mut Tabs, labels: impl ExactSizeIterator<Item = &'static str>) {
    if labels.len() != tabs.labels.len() {
        let chosen = tabs.selected;
        *tabs = Tabs::new(labels);
        if chosen < tabs.labels.len() {
            tabs.selected = chosen;
        }
    }
}

/// How long the screen goes by a tap alone. The answer comes by the house's scene and the phones'
/// server; after this time without it the screen shows what the server says.
const WISH: Duration = Duration::from_secs(4);

/// The state of the tab.
#[derive(Clone, Debug)]
pub struct Audience {
    hall: Hall,
    /// Day or night as the last tap asked for it, until the server says so too.
    wish: Option<(bool, Instant)>,
    /// The buttons, in the order of SCENES.
    pub buttons: [Button; 2],
}

impl Default for Audience {
    fn default() -> Self {
        Audience { hall: Hall::new(), wish: None, buttons: SCENES.map(|(_, label, _)| Button::new(ButtonKind::Secondary, label)) }
    }
}

impl Audience {
    /// What the bundle said last.
    pub fn update(&mut self, hall: &Hall) {
        let was = self.said();
        self.hall = hall.clone();
        // the server went over to what the tap asked for. What it said before the tap reached it
        // comes again with every phone that joins, and is no answer.
        if self.said() != was && self.said() == self.wish.map(|(day, _)| day) {
            self.wish = None;
        }
    }

    /// A tap sent scene `id` on its way: the screen begins with the tap, not with the answer. Not
    /// while the server is away: then no phone follows.
    pub fn asked(&mut self, id: u32, now: Instant) {
        if self.hall.connected {
            self.wish = Some((id == SCENES[0].2, now));
        }
    }

    /// The house has an audience: the tab is there.
    pub fn configured(&self) -> bool {
        self.hall.configured
    }

    /// The count is what the server says now: it is heard, and so is the bundle (`house_link`).
    pub fn live(&self, house_link: bool) -> bool {
        house_link && self.hall.connected
    }

    /// The big line: "87 lights online".
    pub fn count(&self, house_link: bool) -> String {
        match self.hall.online {
            _ if !self.live(house_link) => "Offline".to_string(),
            0 => "No lights online".to_string(),
            1 => "1 light online".to_string(),
            n => format!("{n} lights online"),
        }
    }

    /// The line under it: what the connection is like, and what the phones show.
    pub fn status(&self, house_link: bool) -> &'static str {
        if !house_link {
            return "No link to the house's data";
        }
        if !self.hall.connected {
            return "Connecting to the audience's server";
        }
        match self.hall.mode.enum_value() {
            Ok(AudienceMode::AUDIENCE_DAY) => "Connected · day on every phone",
            Ok(AudienceMode::AUDIENCE_NIGHT) => "Connected · night on every phone",
            _ => "Connected",
        }
    }

    /// Day or night on the screen: as the last tap asked, else what the phones show.
    pub fn day(&self) -> Option<bool> {
        self.wish.map(|(day, _)| day).or_else(|| self.said())
    }

    /// The phones show day, or night, as the server says; None while nobody says.
    fn said(&self) -> Option<bool> {
        match self.hall.mode.enum_value() {
            Ok(AudienceMode::AUDIENCE_DAY) => Some(true),
            Ok(AudienceMode::AUDIENCE_NIGHT) => Some(false),
            _ => None,
        }
    }

    /// Which seats are lit; none while the count is not live.
    pub fn lit(&self, house_link: bool) -> [bool; SEATS] {
        let mut lit = [false; SEATS];
        if self.live(house_link) {
            for seat in &self.hall.lights {
                if let Some(on) = (*seat as usize).checked_sub(1).and_then(|i| lit.get_mut(i)) {
                    *on = true;
                }
            }
        }
        lit
    }

    /// A gesture on a node of the screen: the scene a tap on a button asks for.
    pub fn on(&mut self, node: &str, gesture: Gesture) -> Option<u32> {
        let i = SCENES.iter().position(|(name, ..)| *name == node)?;
        (self.buttons[i].on(gesture) == Some(ButtonEvent::Clicked)).then_some(SCENES[i].2)
    }

    /// After every action: a button says while its scene is on its way, and a tap that got no answer
    /// is forgotten.
    pub fn follow(&mut self, on_its_way: impl Fn(u32) -> bool, now: Instant) {
        self.wish = self.wish.filter(|(_, since)| now.saturating_duration_since(*since) < WISH);
        for (button, (_, label, id)) in self.buttons.iter_mut().zip(SCENES) {
            let now = if on_its_way(id) { format!("{label} …") } else { label.to_string() };
            if button.label != now {
                button.label = now;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hall(connected: bool, lights: &[u32], mode: AudienceMode) -> Audience {
        let mut h = Hall::new();
        (h.configured, h.connected, h.online, h.lights, h.mode) = (true, connected, lights.len() as u32, lights.to_vec(), mode.into());
        let mut a = Audience::default();
        a.update(&h);
        a
    }

    #[test]
    fn a_house_without_the_bundle_has_no_audience() {
        assert!(!Audience::default().configured());
        assert!(hall(false, &[], AudienceMode::AUDIENCE_MODE_UNKNOWN).configured(), "a server that is away does not take the tab away");
    }

    #[test]
    fn the_tab_comes_and_goes_with_the_house_s_audience_and_the_chosen_one_stays() {
        const LABELS: [&str; 3] = ["Overview", "Rooms", "Audience"];
        let mut tabs = Tabs::new(["Overview", "Rooms"]);
        let mut says = |a: &Audience, choose: Option<usize>| {
            set_labels(&mut tabs, LABELS[..if a.configured() { 3 } else { 2 }].iter().copied());
            tabs.selected = choose.unwrap_or(tabs.selected);
            (tabs.labels.len(), tabs.selected)
        };
        let (none, there, away) = (Audience::default(), hall(true, &[1], AudienceMode::AUDIENCE_DAY), hall(false, &[], AudienceMode::AUDIENCE_MODE_UNKNOWN));
        assert_eq!(says(&none, Some(1)), (2, 1));
        assert_eq!(says(&there, None), (3, 1), "it comes and changes nothing else");
        says(&there, Some(2));
        assert_eq!(says(&away, None), (3, 2), "the server or its bundle starts again: the screen stays");
        assert_eq!(says(&none, None), (2, 0), "the house has no audience any more: the first tab");
    }

    #[test]
    fn the_count_reads_as_a_sentence() {
        let count = |n: u32| hall(true, &(1..=n).collect::<Vec<_>>(), AudienceMode::AUDIENCE_NIGHT).count(true);
        assert_eq!([count(0), count(1), count(87)], ["No lights online", "1 light online", "87 lights online"]);
    }

    #[test]
    fn an_old_count_is_never_shown() {
        let a = hall(true, &[1, 200], AudienceMode::AUDIENCE_DAY);
        assert_eq!((a.lit(true)[0], a.lit(true)[1], a.lit(true)[199]), (true, false, true));
        assert_eq!(a.status(true), "Connected · day on every phone");
        // the dashboard bundle is gone: nobody says any more what is online
        assert_eq!((a.count(false).as_str(), a.status(false), a.lit(false)), ("Offline", "No link to the house's data", [false; SEATS]));
        // the server is gone, whatever the message still has
        let a = hall(false, &[1, 2], AudienceMode::AUDIENCE_DAY);
        assert_eq!((a.count(true).as_str(), a.lit(true)), ("Offline", [false; SEATS]));
    }

    #[test]
    fn a_light_that_is_no_seat_is_left_out() {
        let a = hall(true, &[0, 201, u32::MAX, 5], AudienceMode::AUDIENCE_NIGHT);
        assert_eq!(a.lit(true).iter().filter(|on| **on).count(), 1);
    }

    #[test]
    fn a_tap_on_a_button_asks_for_its_scene() {
        let mut a = hall(true, &[], AudienceMode::AUDIENCE_NIGHT);
        let mut tap = |node: &str| {
            assert_eq!(a.on(node, Gesture::DOWN), None);
            a.on(node, Gesture::UP)
        };
        assert_eq!((tap("#audience/morning"), tap("#audience/night"), tap("#audience/count")), (Some(1), Some(4), None));
        assert_eq!(a.on("#audience/morning", Gesture::UP), None, "an up alone is no tap");
    }

    #[test]
    fn a_tap_shows_its_day_at_once_and_the_server_has_the_last_word() {
        use AudienceMode::{AUDIENCE_DAY as DAY, AUDIENCE_NIGHT as NIGHT};
        let says = |a: &mut Audience, mode: AudienceMode, connected: bool| {
            let mut h = Hall::new();
            (h.configured, h.connected, h.mode) = (true, connected, mode.into());
            a.update(&h);
        };
        let (t, late) = (Instant::now(), WISH + Duration::from_millis(1));
        let mut a = hall(true, &[], NIGHT);
        a.asked(1, t);
        assert_eq!((a.day(), a.status(true)), (Some(true), "Connected · night on every phone"), "the line stays what the phones show");
        says(&mut a, NIGHT, true);
        assert_eq!(a.day(), Some(true), "a phone joined before the server had the scene");
        says(&mut a, DAY, true);
        says(&mut a, NIGHT, true);
        assert_eq!(a.day(), Some(false), "answered: from there on the server says it");
        // two taps: the answer to the first one does not turn the screen back
        a.asked(1, t);
        a.asked(4, t);
        says(&mut a, DAY, true);
        assert_eq!(a.day(), Some(false));
        says(&mut a, NIGHT, true);
        assert!(a.wish.is_none());
        // no answer: what the server says, after a while
        a.asked(1, t);
        a.follow(|_| false, t + WISH / 2);
        assert_eq!(a.day(), Some(true));
        a.follow(|_| false, t + late);
        assert_eq!(a.day(), Some(false));
        says(&mut a, NIGHT, false);
        a.asked(1, t);
        assert_eq!(a.day(), Some(false), "without the server no phone would follow");
    }

    #[test]
    fn a_button_says_that_its_scene_runs() {
        let mut a = Audience::default();
        a.follow(|id| id == 1, Instant::now());
        assert_eq!((a.buttons[0].label.as_str(), a.buttons[1].label.as_str()), ("Good morning …", "Good night"));
        a.follow(|_| false, Instant::now());
        assert_eq!(a.buttons[0].label, "Good morning");
    }

    #[test]
    fn a_touch_on_the_light_copies_does_what_the_dashboard_does() {
        for (twin, own) in TWINS {
            assert!(own.contains(twin.trim_start_matches("#audience/")), "{twin} is another button than {own}");
            assert_eq!((meant(twin.to_string()), meant(format!("{twin}/#tabs/tab-1"))), (own.to_string(), format!("{own}/#tabs/tab-1")));
        }
        for own in ["#audience/morning", "#audience/night", "#audience/tabsy", "#status/wifi", "#dropdown/item/1"] {
            assert_eq!(meant(own.to_string()), own);
        }
    }
}
