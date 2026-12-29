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

//! The sheet of the house's whole activity log (design/activity-patch.js #activity), opened by
//! "View all" beside the last events on the Automations screen: every event the bundle keeps, the
//! newest first, each a row of the library's #list-item with its time at the end. The rows only
//! tell something: a finger on them scrolls the list. An open sheet follows the log; without an
//! event it says so in one row.
//!
//! The module needs neither harry nor the binder.

use everyware_ui_core::button::{ButtonEvent, Icon, IconButton, IconButtonKind};
use everyware_ui_core::gesture::Gesture;
use everyware_ui_core::list_item::{ListItem, ListItemKind, ListItemLines};
use everyware_ui_core::list_view::ListView;
use everyware_ui_core::pressable::Pressable;
use everyware_ui_core::sheet::{Layout, Sheet};
use std::time::Instant;

/// The sheet's layout in the design (a dialog).
pub const ACTIVITY_LAYOUT: Layout = Layout::Dialog;
/// The rows: 72 high, 8 between them.
const PITCH: f32 = 80.0;

/// The sheet and "View all", which opens it.
#[derive(Clone, Debug)]
pub struct ActivitySheet {
    pub sheet: Sheet,
    pub close: IconButton,
    pub list: ListView,
    all: Pressable,
}

impl Default for ActivitySheet {
    fn default() -> Self {
        ActivitySheet {
            sheet: Sheet::new(ACTIVITY_LAYOUT),
            close: IconButton::new(IconButtonKind::Tonal, Icon::Close),
            list: ListView::new([], 0.0, PITCH),
            all: Pressable::default(),
        }
    }
}

impl ActivitySheet {
    /// Takes the height of the list's slot (0 in a design without the sheet).
    pub fn resize(&mut self, height: f32) {
        self.list = ListView::new(self.list.rows().to_vec(), height, PITCH);
    }

    pub fn is_open(&self) -> bool {
        self.sheet.is_open()
    }

    /// A gesture on "View all": whether it opened the sheet, on the newest event. The rows come
    /// with `follow`.
    pub fn on_all(&mut self, gesture: Gesture) -> bool {
        let tapped = self.all.on(gesture);
        if tapped {
            self.list = ListView::new([], self.list.view_h(), PITCH);
            self.sheet.open();
        }
        tapped
    }

    /// A gesture while the sheet is open: the scrim and the close button close it, the list
    /// scrolls.
    pub fn on(&mut self, node: &str, gesture: Gesture, now: Instant) {
        match node {
            "#activity/scrim" if matches!(gesture, Gesture::Up { inside: true, .. }) => self.sheet.close(),
            "#activity/close" => {
                if self.close.on(gesture) == Some(ButtonEvent::Clicked) {
                    self.sheet.close();
                }
            }
            _ => {
                if let Some(rest) = node.strip_prefix("#activity/list").filter(|r| r.is_empty() || r.starts_with('/')) {
                    let row = rest.strip_prefix('/').and_then(|r| r.parse().ok());
                    // no row takes a tap: nothing is chosen
                    let _ = self.list.on(row, gesture, now);
                }
            }
        }
    }

    /// The events as they are now: what happened, and when.
    pub fn follow(&mut self, events: impl IntoIterator<Item = (String, String)>) {
        self.list.set_rows(events.into_iter().map(|(what, when)| {
            ListItem::new(ListItemKind::Text, what, "").lines(ListItemLines::One).wide().trailing_text(when).passive()
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn events(n: usize) -> Vec<(String, String)> {
        (0..n).map(|i| (format!("event {i}"), format!("0{}:00", i % 10))).collect()
    }

    /// An open sheet with `n` events and a list 680 high.
    fn open(n: usize) -> ActivitySheet {
        let mut a = ActivitySheet::default();
        a.resize(680.0);
        assert!(!a.on_all(Gesture::DOWN) && a.on_all(Gesture::UP));
        a.follow(events(n));
        a
    }

    #[test]
    fn view_all_opens_the_whole_log_with_the_time_of_each_event() {
        let mut a = ActivitySheet::default();
        a.on_all(Gesture::DOWN);
        a.on_all(Gesture::Up { x: 900.0, y: 0.0, inside: false, velocity: 0.0, velocity_x: 0.0 });
        assert!(!a.is_open(), "the finger left it");
        let a = open(30);
        assert!(a.is_open());
        assert_eq!(a.list.rows().len(), 30);
        let row = &a.list.rows()[1];
        assert_eq!((row.title.as_str(), row.trailing_text.as_str(), row.takes_taps()), ("event 1", "01:00", false));
        assert!(a.list.max_scroll() > 0.0, "more than fits: it scrolls");
    }

    #[test]
    fn it_closes_on_its_button_and_beside_the_card_only() {
        let now = Instant::now();
        for node in ["#activity/close", "#activity/scrim"] {
            let mut a = open(3);
            a.on("#activity/card", Gesture::UP, now);
            a.on("#activity/list/1", Gesture::DOWN, now);
            a.on("#activity/list/1", Gesture::UP, now);
            assert!(a.is_open());
            a.on(node, Gesture::DOWN, now);
            assert!(a.is_open());
            a.on(node, Gesture::UP, now);
            assert!(!a.is_open(), "{node}");
        }
    }

    #[test]
    fn a_finger_on_a_row_scrolls_and_the_next_opening_starts_at_the_newest() {
        let mut a = open(30);
        let now = Instant::now();
        a.on("#activity/list/4", Gesture::down(0.0, 500.0), now);
        a.on("#activity/list/4", Gesture::Move { x: 0.0, y: 300.0, inside: false }, now);
        a.on("#activity/list/4", Gesture::Up { x: 0.0, y: 300.0, inside: false, velocity: 0.0, velocity_x: 0.0 }, now);
        assert!(a.list.scroll_at(now) > 0.0);
        // the log goes on under the finger's place
        a.follow(events(30));
        assert!(a.list.scroll_at(now) > 0.0);
        a.on("#activity/close", Gesture::DOWN, now);
        a.on("#activity/close", Gesture::UP, now);
        a.on_all(Gesture::DOWN);
        a.on_all(Gesture::UP);
        a.follow(events(30));
        assert_eq!(a.list.scroll_at(now), 0.0);
    }
}
