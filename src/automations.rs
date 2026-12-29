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

//! The Automations tab (design/screens-patch.js #automations), the room's scenes on the Rooms tab
//! and the header's presence: what the house's automations bundle keeps (topic automations,
//! through the dashboard bundle: screen_binder.rs), shown in words, and the commands for it.
//!
//! The bundle sends information only: which trigger, which devices, what failed. How a routine
//! or an event reads on the screen is decided here. A switch, the presence and a scene show at
//! once what the finger asked for and wait at most PENDING for the bundle to say the same.
//!
//! The module needs neither harry nor the binder: actions.rs sends the commands it returns.

use crate::rooms::{self, Room, RoomEndpoint};
use everyware_catalog::automations::automation_action::What;
use everyware_catalog::automations::automation_trigger::When;
use everyware_catalog::automations::{
    AutomationAction, AutomationDevice, AutomationEvent, AutomationKind, AutomationProblemKind, AutomationQuantity, AutomationRule, AutomationScene, AutomationSource, AutomationTarget, AutomationTrigger, Automations as House, HousePresence,
};
use everyware_catalog::automations_service::automations_command::Command;
use everyware_catalog::automations_service::{AutomationsCommand, AutomationsRunScene, AutomationsSetPresence, AutomationsSetRuleEnabled};
use everyware_ui_core::button::{Button, ButtonEvent, ButtonKind};
use everyware_ui_core::dropdown::Dropdown;
use everyware_ui_core::gesture::Gesture;
use everyware_ui_core::list_item::{ListItem, ListItemEvent, ListItemKind};
use everyware_ui_core::list_view::{ListEvent, ListView};
use jiff::tz::TimeZone;
use jiff::Timestamp;
use std::time::Instant;

/// The scene cards, the room's scene buttons and the lines of the recent activity in the design.
pub const CARDS: usize = 4;
pub const ROOM_SCENES: usize = 3;
pub const EVENTS: usize = 3;
/// The routines' rows (design/screens-patch.js ROW_H and ROW_GAP).
const ROW_PITCH: f32 = 80.0;
/// How long a control waits for the bundle, as a device's (rooms.rs).
const PENDING: std::time::Duration = rooms::PENDING;
/// The most devices a scene is told (AutomationsRunScene.only).
const MAX_ONLY: usize = 128;
/// An event has one line on the screen: about so many letters fit.
const EVENT_CHARS: usize = 44;
/// The presences in the header's dropdown, in its order (state.rs Dashboard).
pub const PRESENCES: [HousePresence; 3] = [HousePresence::HOUSE_AT_HOME, HousePresence::HOUSE_AWAY, HousePresence::HOUSE_ASLEEP];

/// What a gesture on the list of routines asks for.
#[derive(Clone, Debug, PartialEq)]
pub enum RoutineEvent {
    /// A command for the bundle.
    Command(AutomationsCommand),
    /// A tap on the row: open this routine.
    Open(u32),
}

/// A scene on its way, in the whole house (no room) or in one room: its request, when it was
/// asked for, and the last event of it there before that.
#[derive(Clone, Debug)]
struct Running {
    id: u32,
    room: String,
    request: u32,
    at: Instant,
    before: Option<AutomationEvent>,
}

/// What the finger set and the bundle has not said yet: the request that asks for it, and when.
#[derive(Clone, Debug)]
struct Asked<T> {
    value: T,
    request: u32,
    at: Instant,
}

/// The state of the tab.
#[derive(Clone, Debug)]
pub struct Automations {
    /// What the bundle said last; None until its first message.
    house: Option<House>,
    /// The devices of the house, for their names.
    devices: Vec<RoomEndpoint>,
    /// The routines, in the bundle's order.
    pub routines: ListView,
    /// The scenes meant for one room (#rooms/scene-<i>).
    pub room_scenes: Vec<Button>,
    /// The finger is on this scene card.
    pressed: Option<usize>,
    running: Vec<Running>,
    /// Switches the finger set (the routine, on or off), until the bundle says the same.
    switched: Vec<Asked<(u32, bool)>>,
    presence: Option<Asked<HousePresence>>,
    /// The number of the last command that went out (`stamp`).
    requests: u32,
    hour24: bool,
}

impl Default for Automations {
    fn default() -> Self {
        Automations {
            house: None,
            devices: Vec::new(),
            routines: ListView::new([], 0.0, ROW_PITCH),
            room_scenes: Vec::new(),
            pressed: None,
            running: Vec::new(),
            switched: Vec::new(),
            presence: None,
            requests: 0,
            hour24: true,
        }
    }
}

impl Automations {
    /// Takes the height of the routines' slot (0 in a design without the screen).
    pub fn resize(&mut self, height: f32) {
        self.routines = ListView::new(self.rows(), height, ROW_PITCH);
    }

    /// The house's automations as the bundle has them now.
    pub fn update(&mut self, house: &House, presence: &mut Dropdown) {
        self.switched.retain(|s| house.rules.iter().any(|r| r.id == s.value.0 && r.enabled != s.value.1));
        self.running.retain(|r| last_run(house, r.id, &r.room) == r.before.as_ref());
        self.presence.take_if(|p| house.presence.enum_value() == Ok(p.value));
        self.house = Some(house.clone());
        let names: Vec<String> = self.scenes(true).map(|s| s.name.clone()).collect();
        if names.iter().ne(self.room_scenes.iter().map(|b| &b.label)) {
            self.room_scenes = names.into_iter().map(|n| Button::new(ButtonKind::Secondary, n)).collect();
        }
        self.show(presence);
    }

    /// The devices of the house: the routines name them.
    pub fn set_devices(&mut self, devices: &[RoomEndpoint]) {
        if self.devices != devices {
            self.devices = devices.to_vec();
            self.refresh();
        }
    }

    /// After every action: the clock's format, and what waited too long follows the bundle again.
    pub fn follow(&mut self, hour24: bool, presence: &mut Dropdown, now: Instant) {
        let waits = |at: &Instant| now.saturating_duration_since(*at) < PENDING;
        let before = (self.switched.len(), self.presence.is_some(), self.hour24);
        self.running.retain(|r| waits(&r.at));
        self.switched.retain(|s| waits(&s.at));
        self.presence.take_if(|p| !waits(&p.at));
        self.hour24 = hour24;
        if before != (self.switched.len(), self.presence.is_some(), self.hour24) {
            self.show(presence);
        }
    }

    /// Gives a command its number, which its answer has again.
    pub fn stamp(&mut self, command: &mut AutomationsCommand) {
        self.requests += 1;
        command.request = self.requests;
    }

    /// The bundle's answer to the command with this number: a refused one is taken back.
    pub fn answered(&mut self, request: u32, ok: bool, presence: &mut Dropdown) {
        if ok {
            return;
        }
        self.running.retain(|r| r.request != request);
        self.switched.retain(|s| s.request != request);
        self.presence.take_if(|p| p.request == request);
        self.show(presence);
    }

    /// A command went out (or did not: the bundle is away) after a gesture returned it.
    pub fn sent(&mut self, command: &AutomationsCommand, went_out: bool, presence: &mut Dropdown, now: Instant) {
        let request = command.request;
        if went_out {
            match &command.command {
                Some(Command::RunScene(c)) => {
                    let before = self.house.as_ref().and_then(|h| last_run(h, c.id, &c.room)).cloned();
                    self.running.retain(|r| (r.id, &r.room) != (c.id, &c.room));
                    self.running.push(Running { id: c.id, room: c.room.clone(), request, at: now, before });
                }
                Some(Command::SetRuleEnabled(c)) => {
                    self.switched.retain(|s| s.value.0 != c.id);
                    self.switched.push(Asked { value: (c.id, c.enabled), request, at: now });
                }
                Some(Command::SetPresence(c)) => self.presence = c.presence.enum_value().ok().map(|value| Asked { value, request, at: now }),
                _ => {}
            }
        }
        self.show(presence);
    }

    /// The scenes for the whole house or those for a room, as many as the screen has places for.
    fn scenes(&self, for_room: bool) -> impl Iterator<Item = &AutomationScene> {
        let places = if for_room { ROOM_SCENES } else { CARDS };
        self.house.iter().flat_map(|h| &h.scenes).filter(move |s| s.for_room == for_room).take(places)
    }

    /// The scene of card `i` (0-based): its name, what it is for, and whether it is on its way.
    pub fn card(&self, i: usize) -> Option<(&str, &str, bool)> {
        self.scenes(false).nth(i).map(|s| (s.name.as_str(), s.note.as_str(), self.running.iter().any(|r| r.id == s.id)))
    }

    /// A gesture on scene card `i`: a tap runs the scene in the whole house.
    pub fn on_card(&mut self, i: usize, gesture: Gesture) -> Option<AutomationsCommand> {
        let pressed = self.pressed.take();
        match gesture {
            Gesture::Down { .. } => self.pressed = Some(i),
            Gesture::Move { inside: true, .. } => self.pressed = pressed,
            Gesture::Up { inside: true, .. } if pressed == Some(i) => return self.run(self.scenes(false).nth(i)?.id, None),
            _ => {}
        }
        None
    }

    /// The scene `id` in the whole house, for a button of another tab (audience.rs). It goes out
    /// also while the scene is still on its way: the phones follow at once what a device that does
    /// not answer holds up for the lamps, and may have been told something else since.
    pub fn run_scene(&self, id: u32) -> Option<AutomationsCommand> {
        self.scenes(false).any(|s| s.id == id).then(|| self.command_of(id, None))
    }

    /// The scene `id` is on its way in the whole house.
    pub fn is_running(&self, id: u32) -> bool {
        self.running.iter().any(|r| r.id == id && r.room.is_empty())
    }

    /// A gesture on scene button `i` of the Rooms tab: a tap runs the scene in that room.
    pub fn on_room_scene(&mut self, i: usize, gesture: Gesture, room: Option<&Room>) -> Option<AutomationsCommand> {
        if self.room_scenes.get_mut(i)?.on(gesture) != Some(ButtonEvent::Clicked) {
            return None;
        }
        // without a device in the room the scene would touch the whole house (an empty `only`)
        let room = room.filter(|r| !r.all.is_empty())?;
        self.run(self.scenes(true).nth(i)?.id, Some(room))
    }

    fn run(&self, id: u32, room: Option<&Room>) -> Option<AutomationsCommand> {
        let place = room.map_or("", |r| r.name.as_str());
        if self.running.iter().any(|r| r.id == id && r.room == place) {
            return None;
        }
        Some(self.command_of(id, room))
    }

    fn command_of(&self, id: u32, room: Option<&Room>) -> AutomationsCommand {
        let mut run = AutomationsRunScene::new();
        run.id = id;
        if let Some(room) = room {
            run.only = room.all.iter().take(MAX_ONLY).map(|e| device(e.key())).collect();
            run.room = room.name.clone();
        }
        command(Command::RunScene(run))
    }

    /// A gesture on the list of routines: on a row's switch (`part`), on the row, or on none.
    pub fn on_routines(&mut self, row: Option<usize>, part: Option<&str>, gesture: Gesture, now: Instant) -> Option<RoutineEvent> {
        let id = |list: &Self, row: usize| list.house.as_ref()?.rules.get(row).map(|r| r.id);
        if let (Some(row), Some(part)) = (row, part) {
            let ListItemEvent::Toggled(on) = self.routines.on_part(row, part, gesture, now)? else { return None };
            let mut c = AutomationsSetRuleEnabled::new();
            (c.id, c.enabled) = (id(self, row)?, on);
            return Some(RoutineEvent::Command(command(Command::SetRuleEnabled(c))));
        }
        let ListEvent::Chosen(row) = self.routines.on(row, gesture, now)?;
        id(self, row).map(RoutineEvent::Open)
    }

    /// The routine with this id, as the bundle has it.
    pub fn rule(&self, id: u32) -> Option<&AutomationRule> {
        self.house.as_ref()?.rules.iter().find(|r| r.id == id)
    }

    /// The devices of the house.
    pub fn devices(&self) -> &[RoomEndpoint] {
        &self.devices
    }

    /// The command for the presence the user picked in the header.
    pub fn set_presence(i: usize) -> Option<AutomationsCommand> {
        let mut c = AutomationsSetPresence::new();
        c.presence = (*PRESENCES.get(i)?).into();
        Some(command(Command::SetPresence(c)))
    }

    /// The last events, the newest first: what happened and when, short, for the lines on the
    /// screen. Before the bundle's first message and while nothing happened one line that says so.
    pub fn activity(&self, now: Timestamp, tz: &TimeZone) -> Vec<(String, String)> {
        self.events(EVENTS, |e| (cut(&event_text(e, &self.devices, self.hour24)), when_text(e.time, now, tz, self.hour24, false)))
    }

    /// Every event the bundle keeps, whole, with the time on another day too, for the sheet
    /// (activity.rs); without one the same line.
    pub fn whole_activity(&self, now: Timestamp, tz: &TimeZone) -> Vec<(String, String)> {
        self.events(usize::MAX, |e| (event_text(e, &self.devices, self.hour24), when_text(e.time, now, tz, self.hour24, true)))
    }

    fn events(&self, most: usize, texts: impl Fn(&AutomationEvent) -> (String, String)) -> Vec<(String, String)> {
        let Some(house) = &self.house else { return vec![("Waiting for the house".to_string(), String::new())] };
        if house.log.is_empty() {
            return vec![("Nothing has happened yet".to_string(), String::new())];
        }
        house.log.iter().take(most).map(texts).collect()
    }

    fn rows(&self) -> Vec<ListItem> {
        let rules = self.house.iter().flat_map(|h| &h.rules);
        rules
            .map(|r| {
                let on = self.switched.iter().find(|s| s.value.0 == r.id).map_or(r.enabled, |s| s.value.1);
                let (title, subtitle) = rule_texts(r, &self.devices, self.hour24);
                ListItem::new(ListItemKind::Toggle, title, subtitle).wide().id(r.id.to_string()).toggled(on)
            })
            .collect()
    }

    /// The rows again; none stays selected (a tap opens the routine).
    fn refresh(&mut self) {
        let rows = self.rows();
        self.routines.set_rows(rows);
        self.routines.select(None);
    }

    fn show(&mut self, presence: &mut Dropdown) {
        self.refresh();
        let published = self.house.as_ref().and_then(|h| h.presence.enum_value().ok());
        let shown = self.presence.as_ref().map(|p| p.value).or(published);
        if let Some(i) = shown.and_then(|p| PRESENCES.iter().position(|q| *q == p)) {
            presence.selected = i;
        }
    }
}

/// The scene card a node of the screen is (`#automations/scene-<i>`, 1-based) as its 0-based
/// index; the same for the buttons of a room (`#rooms/scene-<i>`).
pub fn scene_index(prefix: &str, node: &str, places: usize) -> Option<usize> {
    let i = node.strip_prefix(prefix)?.strip_prefix("/scene-")?.parse::<usize>().ok()?.checked_sub(1)?;
    (i < places).then_some(i)
}

/// The last run of a scene in the log, in the whole house (no room) or in a room.
fn last_run<'a>(house: &'a House, id: u32, room: &str) -> Option<&'a AutomationEvent> {
    house.log.iter().find(|e| e.source.enum_value() == Ok(AutomationSource::AUTOMATION_SCENE) && e.id == id && e.room == room)
}

/// A command for the bundle.
pub fn command(c: Command) -> AutomationsCommand {
    let mut message = AutomationsCommand::new();
    message.command = Some(c);
    message
}

/// A device as the bundle names it.
pub fn device((node_id, endpoint): (u64, u32)) -> AutomationDevice {
    let mut d = AutomationDevice::new();
    (d.node_id, d.endpoint) = (node_id, endpoint);
    d
}

/// A routine's row: its name over what it does, or without a name when over what.
fn rule_texts(r: &AutomationRule, devices: &[RoomEndpoint], hour24: bool) -> (String, String) {
    let when = trigger_text(r.trigger.as_ref(), r.only_dark, devices, hour24);
    let what = actions_text(&r.actions, devices);
    if r.name.is_empty() {
        (when, what)
    } else {
        (r.name.clone(), format!("{when} · {what}"))
    }
}

/// A device by the house's name for it, else by its kind and room; None: the house has no such
/// device.
pub fn device_name(d: &AutomationDevice, devices: &[RoomEndpoint]) -> Option<String> {
    let e = devices.iter().find(|e| e.key() == (d.node_id, d.endpoint))?;
    Some(endpoint_name(e))
}

/// The name of an endpoint of the house.
pub fn endpoint_name(e: &RoomEndpoint) -> String {
    let name = e.name.trim();
    if name.is_empty() { format!("{} {}", e.room_name(), rooms::default_name(e.device_type).to_lowercase()) } else { name.to_string() }
}

/// When a routine runs.
pub fn trigger_text(trigger: Option<&AutomationTrigger>, only_dark: bool, devices: &[RoomEndpoint], hour24: bool) -> String {
    let named = |d: Option<&AutomationDevice>| d.map(|d| device_name(d, devices).unwrap_or_else(|| "Missing device".to_string()));
    let when = match trigger.and_then(|t| t.when.as_ref()) {
        Some(When::AtMinute(m)) => minute_text(*m, hour24),
        Some(When::Sunset(_)) => "Sunset".to_string(),
        Some(When::Threshold(t)) => {
            let (what, limit) = match t.quantity.enum_value() {
                Ok(AutomationQuantity::AUTOMATION_HUMIDITY) => ("Humidity", format!("{} %", number(t.limit))),
                Ok(AutomationQuantity::AUTOMATION_TEMPERATURE) => ("Temperature", format!("{}°", number(t.limit))),
                _ => ("Reading", number(t.limit)),
            };
            let what = named(t.device.as_ref()).map_or_else(|| what.to_string(), |d| format!("{d}: {}", what.to_lowercase()));
            format!("{what} {} {limit}", if t.above { "over" } else { "under" })
        }
        Some(When::Opened(o)) => format!("{} opened", named(o.device.as_ref()).unwrap_or_else(|| "Door or window".to_string())),
        Some(When::Presence(p)) => match p.enum_value() {
            Ok(HousePresence::HOUSE_AT_HOME) => "Coming home",
            Ok(HousePresence::HOUSE_AWAY) => "Leaving home",
            Ok(HousePresence::HOUSE_ASLEEP) => "Going to sleep",
            _ => "Presence",
        }
        .to_string(),
        // a trigger this panel does not know
        _ => "Routine".to_string(),
    };
    if only_dark { format!("{when} after sunset") } else { when }
}

/// "22:30" on a 24-hour clock, "10:30 PM" on the other.
pub fn minute_text(minute: u32, hour24: bool) -> String {
    let (h, m) = (minute / 60 % 24, minute % 60);
    if hour24 {
        return format!("{h:02}:{m:02}");
    }
    let h12 = match h % 12 { 0 => 12, h => h };
    format!("{h12}:{m:02} {}", if h < 12 { "AM" } else { "PM" })
}

/// A number without a needless ".0".
pub fn number(v: f32) -> String {
    let v = (v * 10.0).round() / 10.0;
    format!("{v}")
}

/// What a routine or a scene does: "All lights off, heating to 18°".
pub fn actions_text(actions: &[AutomationAction], devices: &[RoomEndpoint]) -> String {
    let texts: Vec<String> = actions.iter().enumerate().map(|(i, a)| action_text(a, devices, i > 0)).collect();
    texts.join(", ")
}

fn action_text(a: &AutomationAction, devices: &[RoomEndpoint], lower: bool) -> String {
    let who = target_text(a.target.as_ref(), devices, lower);
    match &a.what {
        Some(what @ What::HeatingC(_)) => format!("{who} to {}", what_text(what)),
        Some(what) => format!("{who} {}", what_text(what)),
        None => who,
    }
}

/// What a device is told: "on", "40 %", "21°", "High", "60 % open".
pub fn what_text(what: &What) -> String {
    match what {
        What::On(on) => if *on { "on" } else { "off" }.to_string(),
        What::LevelPercent(v) => format!("{v} %"),
        What::HeatingC(c) => format!("{}°", number(*c)),
        What::FanMode(mode) => mode.clone(),
        What::ClosedPercent(0) => "open".to_string(),
        What::ClosedPercent(100) => "closed".to_string(),
        What::ClosedPercent(v) => format!("{} % open", 100u32.saturating_sub(*v)),
        _ => String::new(),
    }
}

/// The devices an action is for: one by its name, all of a kind in the house or in a room.
pub fn target_text(t: Option<&AutomationTarget>, devices: &[RoomEndpoint], lower: bool) -> String {
    let Some(t) = t else { return "Nothing".to_string() };
    if let Some(d) = t.device.as_ref() {
        return device_name(d, devices).unwrap_or_else(|| "Missing device".to_string());
    }
    let kind = kind_text(t.kind.enum_value().unwrap_or_default());
    if !t.room.is_empty() {
        return format!("{} {kind}", t.room);
    }
    let all = match kind {
        "heating" | "blinds" => kind.to_string(),
        _ => format!("all {kind}"),
    };
    if lower { all } else { capital(&all) }
}

/// A kind of devices, in the plural.
pub fn kind_text(kind: AutomationKind) -> &'static str {
    match kind {
        AutomationKind::AUTOMATION_LIGHT => "lights",
        AutomationKind::AUTOMATION_PLUG => "plugs",
        AutomationKind::AUTOMATION_THERMOSTAT => "heating",
        AutomationKind::AUTOMATION_FAN => "fans",
        AutomationKind::AUTOMATION_COVER => "blinds",
        _ => "devices",
    }
}

pub fn capital(s: &str) -> String {
    let mut chars = s.chars();
    chars.next().map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

/// An event of the log in a few words, a problem before everything else.
fn event_text(e: &AutomationEvent, devices: &[RoomEndpoint], hour24: bool) -> String {
    let who = match e.source.enum_value() {
        Ok(AutomationSource::AUTOMATION_PRESENCE) => {
            return match e.presence.enum_value() {
                Ok(HousePresence::HOUSE_AT_HOME) => "Set to At home",
                Ok(HousePresence::HOUSE_AWAY) => "Set to Away",
                Ok(HousePresence::HOUSE_ASLEEP) => "Set to Asleep",
                _ => "Presence changed",
            }
            .to_string();
        }
        Ok(AutomationSource::AUTOMATION_SCENE) if !e.room.is_empty() => format!("{} in {}", e.name, e.room),
        _ if e.name.is_empty() => trigger_text(e.trigger.as_ref(), false, devices, hour24),
        _ => e.name.clone(),
    };
    if e.paused {
        return format!("{who} rests: it ran too often");
    }
    let Some(p) = e.problems.first() else { return format!("{who} ran") };
    let target = p.target.as_ref();
    let named = target.is_some_and(|t| t.device.is_some());
    let what = match p.kind.enum_value() {
        Ok(AutomationProblemKind::AUTOMATION_MISSING) if named => "a device is missing".to_string(),
        Ok(AutomationProblemKind::AUTOMATION_MISSING) => format!("no {}", kind_text(target.map(|t| t.kind.enum_value().unwrap_or_default()).unwrap_or_default())),
        Ok(AutomationProblemKind::AUTOMATION_OFFLINE) => format!("{} offline", target_text(target, devices, true)),
        Ok(AutomationProblemKind::AUTOMATION_UNSUPPORTED) => format!("{} cannot do it", target_text(target, devices, true)),
        _ => format!("{} did not answer", target_text(target, devices, true)),
    };
    match e.problem_count.saturating_sub(1) {
        0 => format!("{who}: {what}"),
        more => format!("{who}: {what}, {more} more"),
    }
}

/// When an event was: the time for today, else the date (`whole`: and the time); nothing while the
/// clock was not set.
fn when_text(time: i64, now: Timestamp, tz: &TimeZone, hour24: bool, whole: bool) -> String {
    let Some(at) = Timestamp::from_second(time).ok().filter(|_| time > 0) else { return String::new() };
    let at = at.to_zoned(tz.clone());
    if at.date() == now.to_zoned(tz.clone()).date() {
        crate::agenda::time_text(&at, hour24)
    } else if whole {
        format!("{} · {}", crate::agenda::date_label(at.date()), crate::agenda::time_text(&at, hour24))
    } else {
        crate::agenda::date_label(at.date())
    }
}

/// One line on the screen.
fn cut(text: &str) -> String {
    if text.chars().count() <= EVENT_CHARS {
        return text.to_string();
    }
    let kept: String = text.chars().take(EVENT_CHARS - 1).collect();
    format!("{}…", kept.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;
    use everyware_catalog::automations::{AutomationOpened, AutomationProblem, AutomationSunset, AutomationThreshold};
    use everyware_ui_core::list_item::PART_TOGGLE;

    fn scene(id: u32, name: &str, for_room: bool) -> AutomationScene {
        AutomationScene { id, name: name.to_string(), note: "a note".to_string(), for_room, ..Default::default() }
    }

    fn target(kind: AutomationKind) -> AutomationTarget {
        AutomationTarget { kind: kind.into(), ..Default::default() }
    }

    fn act(target: AutomationTarget, what: What) -> AutomationAction {
        AutomationAction { target: Some(target).into(), what: Some(what), ..Default::default() }
    }

    fn rule(id: u32, when: When, actions: Vec<AutomationAction>) -> AutomationRule {
        AutomationRule { id, trigger: Some(AutomationTrigger { when: Some(when), ..Default::default() }).into(), actions, ..Default::default() }
    }

    fn house() -> House {
        House {
            presence: HousePresence::HOUSE_AT_HOME.into(),
            scenes: vec![scene(1, "Good morning", false), scene(5, "Evening", true), scene(2, "Away", false)],
            rules: vec![
                rule(1, When::Sunset(AutomationSunset::new()), vec![act(target(AutomationKind::AUTOMATION_LIGHT), What::LevelPercent(40))]),
                rule(2, When::AtMinute(1350), vec![act(target(AutomationKind::AUTOMATION_LIGHT), What::On(false)), act(target(AutomationKind::AUTOMATION_THERMOSTAT), What::HeatingC(18.0))]),
            ],
            ..Default::default()
        }
    }

    fn lamp() -> RoomEndpoint {
        RoomEndpoint { node_id: 7, endpoint: 1, device_type: rooms::DIMMABLE_LIGHT, name: "Reading lamp".into(), room: "Bedroom".into(), online: true, ..Default::default() }
    }

    fn event(source: AutomationSource, id: u32, name: &str) -> AutomationEvent {
        AutomationEvent { time: 1_798_000_000, source: source.into(), id, name: name.to_string(), done: 1, ..Default::default() }
    }

    /// The tab with a house, its presence and the routines' list 744 high.
    fn tab(house: &House) -> (Automations, Dropdown) {
        let (mut a, mut p) = (Automations::default(), Dropdown::new(["At home", "Away", "Asleep"]));
        a.resize(744.0);
        a.update(house, &mut p);
        (a, p)
    }

    #[test]
    fn a_tap_on_a_card_runs_its_scene_once_until_the_log_has_it() {
        let mut h = house();
        let (mut a, mut p) = tab(&h);
        let now = Instant::now();
        assert_eq!((a.card(0), a.card(1).map(|c| c.0), a.card(2)), (Some(("Good morning", "a note", false)), Some("Away"), None));
        assert_eq!(a.on_card(1, Gesture::DOWN), None);
        let run = a.on_card(1, Gesture::UP).expect("the tap runs it");
        assert!(matches!(&run.command, Some(Command::RunScene(r)) if r.id == 2 && r.only.is_empty() && r.room.is_empty()));
        a.sent(&run, true, &mut p, now);
        assert!(a.card(1).unwrap().2 && !a.card(0).unwrap().2);
        a.on_card(1, Gesture::DOWN);
        assert_eq!(a.on_card(1, Gesture::UP), None, "it is on its way");
        // another event is not its end
        h.log.insert(0, event(AutomationSource::AUTOMATION_SCENE, 1, "Good morning"));
        a.update(&h, &mut p);
        assert!(a.card(1).unwrap().2);
        h.log.insert(0, event(AutomationSource::AUTOMATION_SCENE, 2, "Away"));
        a.update(&h, &mut p);
        assert!(!a.card(1).unwrap().2);
    }

    #[test]
    fn the_audience_s_buttons_get_through_while_a_device_hangs() {
        let (mut a, mut p) = tab(&house());
        for tap in 1..=3 {
            let run = a.run_scene(1).unwrap_or_else(|| panic!("tap {tap} does nothing"));
            assert!(matches!(&run.command, Some(Command::RunScene(r)) if r.id == 1 && r.only.is_empty() && r.room.is_empty()));
            a.sent(&run, true, &mut p, Instant::now());
            assert!(a.is_running(1));
        }
        assert!(a.run_scene(99).is_none(), "no such scene in this house");
    }

    #[test]
    fn a_scene_without_an_answer_or_with_a_refusal_can_be_run_again() {
        let (mut a, mut p) = tab(&house());
        let now = Instant::now();
        a.on_card(0, Gesture::DOWN);
        let mut run = a.on_card(0, Gesture::UP).unwrap();
        a.stamp(&mut run);
        // the bundle is away: nothing waits
        a.sent(&run, false, &mut p, now);
        assert!(!a.card(0).unwrap().2);
        a.sent(&run, true, &mut p, now);
        a.answered(run.request, true, &mut p);
        assert!(a.card(0).unwrap().2, "accepted is not done yet");
        a.answered(run.request + 1, false, &mut p);
        assert!(a.card(0).unwrap().2, "another command's refusal");
        a.answered(run.request, false, &mut p);
        assert!(!a.card(0).unwrap().2);
        a.sent(&run, true, &mut p, now);
        a.follow(true, &mut p, now + PENDING);
        assert!(!a.card(0).unwrap().2);
    }

    #[test]
    fn a_finger_that_leaves_a_card_runs_nothing() {
        let (mut a, _) = tab(&house());
        a.on_card(0, Gesture::DOWN);
        a.on_card(0, Gesture::Move { x: 0.0, y: 0.0, inside: false });
        assert_eq!(a.on_card(0, Gesture::UP), None);
        a.on_card(0, Gesture::DOWN);
        assert_eq!(a.on_card(1, Gesture::UP), None, "up on another card");
    }

    #[test]
    fn a_rooms_scene_names_the_rooms_devices_and_an_empty_room_runs_nothing() {
        let (mut a, _) = tab(&house());
        assert_eq!(a.room_scenes.iter().map(|b| b.label.as_str()).collect::<Vec<_>>(), ["Evening"]);
        let room = Room { name: "Bedroom".into(), all: vec![lamp()], ..Default::default() };
        a.on_room_scene(0, Gesture::DOWN, Some(&room));
        let run = a.on_room_scene(0, Gesture::UP, Some(&room)).unwrap();
        assert!(matches!(&run.command, Some(Command::RunScene(r)) if r.id == 5 && r.room == "Bedroom" && r.only == vec![device((7, 1))]));
        // `only` empty is the whole house: never from a room
        for room in [None, Some(&Room { name: "Office".into(), ..Default::default() })] {
            a.on_room_scene(0, Gesture::DOWN, room);
            assert_eq!(a.on_room_scene(0, Gesture::UP, room), None);
        }
        assert_eq!(a.on_room_scene(2, Gesture::DOWN, Some(&room)), None);
    }

    #[test]
    fn a_rooms_scene_does_not_hold_up_the_same_scene_in_another_room() {
        let mut h = house();
        let (mut a, mut p) = tab(&h);
        let now = Instant::now();
        let room = |name: &str| Room { name: name.into(), all: vec![lamp()], ..Default::default() };
        let run = |a: &mut Automations, p: &mut Dropdown, name: &str| {
            a.on_room_scene(0, Gesture::DOWN, Some(&room(name)));
            let mut c = a.on_room_scene(0, Gesture::UP, Some(&room(name)))?;
            a.stamp(&mut c);
            a.sent(&c, true, p, now);
            Some(c.request)
        };
        let bedroom = run(&mut a, &mut p, "Bedroom").unwrap();
        assert!(run(&mut a, &mut p, "Office").is_some());
        assert!(run(&mut a, &mut p, "Bedroom").is_none() && run(&mut a, &mut p, "Office").is_none(), "each is on its way");
        // the Bedroom's is refused, the Office's is done: each on its own
        a.answered(bedroom, false, &mut p);
        assert!(run(&mut a, &mut p, "Office").is_none() && run(&mut a, &mut p, "Bedroom").is_some());
        h.log.insert(0, AutomationEvent { room: "Office".into(), ..event(AutomationSource::AUTOMATION_SCENE, 5, "Evening") });
        a.update(&h, &mut p);
        assert!(run(&mut a, &mut p, "Bedroom").is_none() && run(&mut a, &mut p, "Office").is_some());
    }

    #[test]
    fn a_routines_switch_keeps_what_the_finger_set_until_the_bundle_says_it() {
        let mut h = house();
        let (mut a, mut p) = tab(&h);
        let now = Instant::now();
        let on = |a: &Automations| a.routines.rows().iter().map(|r| r.toggle.value).collect::<Vec<_>>();
        a.on_routines(Some(1), Some(PART_TOGGLE), Gesture::DOWN, now);
        let Some(RoutineEvent::Command(mut c)) = a.on_routines(Some(1), Some(PART_TOGGLE), Gesture::UP, now) else { panic!("no command") };
        a.stamp(&mut c);
        assert!(matches!(&c.command, Some(Command::SetRuleEnabled(e)) if e.id == 2 && e.enabled));
        a.sent(&c, true, &mut p, now);
        a.update(&h, &mut p);
        assert_eq!(on(&a), [false, true], "an older message does not flip it back");
        h.rules[1].enabled = true;
        a.update(&h, &mut p);
        h.rules[1].enabled = false;
        a.update(&h, &mut p);
        assert_eq!(on(&a), [false, false], "the bundle said it: from now on its word counts");
        // refused, too late, or not sent: back to the bundle's
        a.sent(&c, true, &mut p, now);
        a.answered(c.request, false, &mut p);
        assert_eq!(on(&a), [false, false]);
        a.sent(&c, true, &mut p, now);
        a.follow(true, &mut p, now + PENDING);
        assert_eq!(on(&a), [false, false]);
        a.on_routines(Some(1), Some(PART_TOGGLE), Gesture::DOWN, now);
        a.on_routines(Some(1), Some(PART_TOGGLE), Gesture::UP, now);
        a.sent(&c, false, &mut p, now);
        assert_eq!(on(&a), [false, false]);
    }

    #[test]
    fn a_tap_on_a_row_opens_the_routine_and_leaves_its_switch() {
        let (mut a, _) = tab(&house());
        let now = Instant::now();
        assert_eq!(a.on_routines(Some(0), None, Gesture::DOWN, now), None);
        assert_eq!(a.on_routines(Some(0), None, Gesture::UP, now), Some(RoutineEvent::Open(1)));
        assert!(!a.routines.rows()[0].toggle.value);
        assert_eq!(a.rule(1).map(|r| r.id), Some(1));
        assert!(a.rule(9).is_none());
    }

    #[test]
    fn the_presence_follows_the_bundle_but_not_over_a_choice_in_flight() {
        let mut h = house();
        let (mut a, mut p) = tab(&h);
        let now = Instant::now();
        assert_eq!(p.value(), "At home");
        h.presence = HousePresence::HOUSE_ASLEEP.into();
        a.update(&h, &mut p);
        assert_eq!(p.value(), "Asleep");
        p.selected = 1;
        let mut c = Automations::set_presence(1).unwrap();
        a.stamp(&mut c);
        assert!(matches!(&c.command, Some(Command::SetPresence(s)) if s.presence.enum_value() == Ok(HousePresence::HOUSE_AWAY)));
        a.sent(&c, true, &mut p, now);
        a.update(&h, &mut p);
        assert_eq!(p.value(), "Away");
        a.answered(c.request, false, &mut p);
        assert_eq!(p.value(), "Asleep");
        a.sent(&c, false, &mut p, now);
        assert_eq!(p.value(), "Asleep", "it did not go out");
        assert!(Automations::set_presence(3).is_none());
    }

    #[test]
    fn a_routine_in_words() {
        let devices = [lamp(), RoomEndpoint { node_id: 8, endpoint: 2, device_type: rooms::CONTACT_SENSOR, ..Default::default() }];
        let texts = |r: &AutomationRule| rule_texts(r, &devices, true);
        let h = house();
        assert_eq!(texts(&h.rules[0]), ("Sunset".to_string(), "All lights 40 %".to_string()));
        assert_eq!(texts(&h.rules[1]), ("22:30".to_string(), "All lights off, heating to 18°".to_string()));
        assert_eq!(rule_texts(&h.rules[1], &devices, false).0, "10:30 PM");
        let one = AutomationTarget { device: Some(device((7, 1))).into(), ..Default::default() };
        let opened = |d| When::Opened(AutomationOpened { device: d, ..Default::default() });
        let mut door = rule(3, opened(Some(device((8, 2))).into()), vec![act(one, What::On(true))]);
        door.only_dark = true;
        assert_eq!(texts(&door), ("Entryway door opened after sunset".to_string(), "Reading lamp on".to_string()));
        door.name = "Welcome".to_string();
        assert_eq!(texts(&door), ("Welcome".to_string(), "Entryway door opened after sunset · Reading lamp on".to_string()));
        assert_eq!(texts(&rule(4, opened(Some(device((9, 9))).into()), vec![])).0, "Missing device opened");
        let damp = AutomationThreshold { quantity: AutomationQuantity::AUTOMATION_HUMIDITY.into(), above: true, limit: 60.0, ..Default::default() };
        let mut bedroom = target(AutomationKind::AUTOMATION_COVER);
        bedroom.room = "Bedroom".to_string();
        let r = rule(5, When::Threshold(damp), vec![act(bedroom, What::ClosedPercent(40)), act(target(AutomationKind::AUTOMATION_FAN), What::FanMode("High".into()))]);
        assert_eq!(texts(&r), ("Humidity over 60 %".to_string(), "Bedroom blinds 60 % open, all fans High".to_string()));
        assert_eq!(texts(&rule(6, When::Presence(HousePresence::HOUSE_AWAY.into()), vec![])).0, "Leaving home");
    }

    #[test]
    fn the_activity_says_what_happened_and_what_was_missing() {
        let mut h = house();
        let tz = TimeZone::UTC;
        let now = Timestamp::from_second(1_798_000_100).unwrap();
        assert_eq!(Automations::default().activity(now, &tz)[0].0, "Waiting for the house");
        assert_eq!(tab(&h).0.activity(now, &tz)[0].0, "Nothing has happened yet");
        assert_eq!(tab(&h).0.whole_activity(now, &tz), [("Nothing has happened yet".to_string(), String::new())]);
        let missing = |kind: AutomationProblemKind, t| AutomationProblem { kind: kind.into(), target: Some(t).into(), ..Default::default() };
        let mut evening = event(AutomationSource::AUTOMATION_SCENE, 5, "Evening");
        evening.room = "Bedroom".into();
        (evening.problems, evening.problem_count) = (vec![missing(AutomationProblemKind::AUTOMATION_MISSING, target(AutomationKind::AUTOMATION_COVER))], 2);
        let mut old = event(AutomationSource::AUTOMATION_RULE, 2, "");
        old.trigger = h.rules[1].trigger.clone();
        old.time -= 86_400;
        let mut away = event(AutomationSource::AUTOMATION_PRESENCE, 0, "");
        (away.presence, away.time) = (HousePresence::HOUSE_AWAY.into(), 0);
        h.log = vec![evening, old, away, event(AutomationSource::AUTOMATION_SCENE, 1, "a fourth")];
        let (mut a, _) = tab(&h);
        a.set_devices(&[lamp()]);
        let lines = a.activity(now, &tz);
        assert_eq!(
            lines,
            [("Evening in Bedroom: no blinds, 1 more", "04:26"), ("22:30 ran", "DEC 22"), ("Set to Away", "")].map(|(a, b)| (a.to_string(), b.to_string()))
        );
        // the sheet has every event, with the time of another day too
        let whole = a.whole_activity(now, &tz);
        assert_eq!((whole.len(), whole[1].1.as_str(), whole[3].0.as_str()), (4, "DEC 22 · 04:26", "a fourth ran"));
        let one = AutomationTarget { device: Some(device((7, 1))).into(), ..Default::default() };
        let mut e = event(AutomationSource::AUTOMATION_RULE, 2, "Night");
        e.problems = vec![missing(AutomationProblemKind::AUTOMATION_OFFLINE, one)];
        e.problem_count = 1;
        assert_eq!(event_text(&e, &[lamp()], true), "Night: Reading lamp offline");
        e.paused = true;
        assert_eq!(event_text(&e, &[lamp()], true), "Night rests: it ran too often");
        assert!(cut(&"word ".repeat(20)).chars().count() <= EVENT_CHARS);
    }

    #[test]
    fn a_node_of_the_design_is_a_scene_or_none() {
        assert_eq!(scene_index("#automations", "#automations/scene-4", CARDS), Some(3));
        assert_eq!(scene_index("#rooms", "#rooms/scene-1", ROOM_SCENES), Some(0));
        for node in ["#automations/scene-5", "#automations/scene-0", "#automations/scenes", "#automations/scene-1/title", "#rooms/scene-1"] {
            assert_eq!(scene_index("#automations", node, CARDS), None, "{node}");
        }
    }
}
