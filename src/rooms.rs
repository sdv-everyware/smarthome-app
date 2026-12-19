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

//! The Rooms tab (design/screens-patch.js #rooms): the house's devices grouped by room, a tab per
//! room, the chosen room's name and summary and a tile per device.
//!
//! The room is the house's (the Matter bundle keeps it, MatterEndpoint.room); a device without
//! one goes where the panel's own word for its kind of device puts it. The tiles show what the
//! devices report; a tile's control gives the command for its device (`RoomEvent::Command`),
//! and a control with a command in flight keeps what the finger set until the device answered
//! or PENDING passed, as the dashboard's tiles do.
//!
//! The module needs neither harry nor the catalog: the screen binder hands it the devices as
//! `RoomEndpoint`s (devices.rs `room_endpoints`), actions.rs turns its commands into
//! MatterCommands.

use everyware_ui::gesture::Gesture;
use everyware_ui::symbol::SymbolIcon;
use everyware_ui::tabs::Tabs;
use everyware_ui::tile::{Tile, TileEvent, TileKind};
use std::time::{Duration, Instant};

/// The most room tabs (#tabs has 2 to 4) and tiles of a room (the design's slots).
pub const MAX_ROOMS: usize = 4;
pub const MAX_TILES: usize = 8;
/// How long a sent command keeps the device's reports off its tile at most (the Matter bundle
/// answers a command within 20 s).
pub const PENDING: Duration = Duration::from_secs(25);
/// The thermostat's setpoint range when the device gives none.
const SETPOINT: (f32, f32) = (7.0, 30.0);
/// The fan's modes on its tile, as the dashboard's fan.
pub const FAN_MODES: [&str; 3] = ["Low", "Med", "High"];

/// Matter device types (Matter Device Library) the panel knows.
pub const ON_OFF_LIGHT: u32 = 0x0100;
pub const DIMMABLE_LIGHT: u32 = 0x0101;
pub const THERMOSTAT: u32 = 0x0301;
pub const FAN: u32 = 0x002B;
pub const HUMIDITY_SENSOR: u32 = 0x0307;

/// A device of the house as the Rooms tab needs it: one endpoint of a node.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RoomEndpoint {
    pub node_id: u64,
    pub endpoint: u32,
    pub device_type: u32,
    /// The house's name for it; empty: none.
    pub name: String,
    /// The house's room for it; empty: none.
    pub room: String,
    pub online: bool,
    /// On/Off.
    pub on: Option<bool>,
    /// Level Control, 0..100 (the cluster's 1..254 scaled).
    pub level: Option<f32>,
    /// Thermostat: the heating setpoint and the room's temperature.
    pub setpoint_c: Option<f32>,
    pub local_c: Option<f32>,
    pub setpoint_limits: Option<(f32, f32)>,
    /// Relative Humidity Measurement.
    pub humidity: Option<f32>,
    /// Fan Control's mode ("Low", "Medium", "High" ...).
    pub fan_mode: Option<String>,
}

impl RoomEndpoint {
    fn key(&self) -> (u64, u32) {
        (self.node_id, self.endpoint)
    }

    /// The room the device is in: the house's, else the panel's word for its kind.
    pub fn room_name(&self) -> String {
        let room = self.room.trim();
        if room.is_empty() {
            default_room(self.device_type).to_string()
        } else {
            room.to_string()
        }
    }

    /// The tile's kind; None for a device without a control on a tile (a sensor).
    fn kind(&self) -> Option<TileKind> {
        match self.device_type {
            ON_OFF_LIGHT => Some(TileKind::Toggle),
            DIMMABLE_LIGHT => Some(TileKind::Slider),
            THERMOSTAT => Some(TileKind::Stepper),
            FAN => Some(TileKind::Segmented),
            _ => None,
        }
    }

    fn is_light(&self) -> bool {
        matches!(self.device_type, ON_OFF_LIGHT | DIMMABLE_LIGHT)
    }
}

/// Where a device without a room of the house goes: the rooms the panel's dashboard names its
/// devices by.
pub fn default_room(device_type: u32) -> &'static str {
    match device_type {
        THERMOSTAT | HUMIDITY_SENSOR => "Living room",
        ON_OFF_LIGHT => "Entryway",
        DIMMABLE_LIGHT => "Bedroom",
        FAN => "Office",
        _ => "Other",
    }
}

/// A device's name while the house gave it none.
fn default_name(device_type: u32) -> &'static str {
    match device_type {
        ON_OFF_LIGHT => "Light",
        DIMMABLE_LIGHT => "Dimmable light",
        THERMOSTAT => "Thermostat",
        FAN => "Fan",
        HUMIDITY_SENSOR => "Humidity",
        _ => "Device",
    }
}

fn symbol(device_type: u32, room: &str) -> SymbolIcon {
    match (device_type, room) {
        (HUMIDITY_SENSOR, _) => SymbolIcon::Droplets,
        (THERMOSTAT, _) => SymbolIcon::House,
        (_, "Living room") => SymbolIcon::Armchair,
        (_, "Entryway") => SymbolIcon::DoorOpen,
        (_, "Bedroom") => SymbolIcon::BedDouble,
        _ => SymbolIcon::House,
    }
}

fn degrees(c: f32) -> String {
    format!("{c:.0}°")
}

/// A tile for the device as it reports itself; None for a device without a tile.
fn tile_of(e: &RoomEndpoint, room: &str) -> Option<Tile> {
    let kind = e.kind()?;
    let title = if e.name.trim().is_empty() { default_name(e.device_type).to_string() } else { e.name.trim().to_string() };
    let on = e.on.unwrap_or(false);
    let (subtitle, value) = match kind {
        TileKind::Toggle => ("On/off light".to_string(), if on { "On" } else { "Off" }.to_string()),
        TileKind::Slider => {
            let percent = if on { e.level.unwrap_or(0.0).round() } else { 0.0 };
            (format!("{} · dimmable", if on { "On" } else { "Off" }), format!("{percent} %"))
        }
        TileKind::Stepper => {
            let state = e.local_c.map_or_else(|| "Thermostat".to_string(), |c| format!("{c:.1}° now"));
            (state, e.setpoint_c.map_or_else(|| "—".to_string(), degrees))
        }
        _ => ("Fan".to_string(), fan_label(e.fan_mode.as_deref()).unwrap_or("—").to_string()),
    };
    let subtitle = if e.online { subtitle } else { "Offline".to_string() };
    let mut tile = Tile::new(kind, symbol(e.device_type, room), title, subtitle).value(value);
    tile.toggle.set(on);
    tile.slider.value = if on { e.level.unwrap_or(0.0) } else { 0.0 };
    if kind == TileKind::Segmented {
        tile.segmented = everyware_ui::segmented::Segmented::new(FAN_MODES);
        if let Some(i) = fan_label(e.fan_mode.as_deref()).and_then(|l| FAN_MODES.iter().position(|m| *m == l)) {
            tile.segmented.select(i);
        }
    }
    tile.press.enabled = e.online;
    Some(tile)
}

/// The fan's mode as its tile names it ("Medium" is "Med").
fn fan_label(mode: Option<&str>) -> Option<&'static str> {
    match mode? {
        "Low" => Some("Low"),
        "Medium" | "Med" => Some("Med"),
        "High" => Some("High"),
        _ => None,
    }
}

/// The tile slot of a node harry reports (`#rooms/tile-<i>`, 1-based, or a part inside it) as
/// its 0-based index; None for another node or a slot the design does not have.
pub fn tile_index(node: &str) -> Option<usize> {
    let rest = node.strip_prefix("#rooms/tile-")?;
    let i = rest.split('/').next()?.parse::<usize>().ok()?.checked_sub(1)?;
    (i < MAX_TILES).then_some(i)
}

/// A device on the Rooms tab: what it reports and its tile.
#[derive(Clone, Debug, PartialEq)]
pub struct RoomDevice {
    pub device: RoomEndpoint,
    pub tile: Tile,
    /// The setpoint the last step sent while its command is in flight: the next step goes on
    /// from it, not from the device's older report.
    pub pending_setpoint: Option<f32>,
}

/// A room and its devices, in the order the bundle reports them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Room {
    pub name: String,
    /// The devices with a tile (at most MAX_TILES).
    pub devices: Vec<RoomDevice>,
    /// Every device of the room, sensors too: the summary reads them.
    pub all: Vec<RoomEndpoint>,
}

impl Room {
    /// "21° · 46 % · 2 of 3 on": the room's temperature and humidity when a device reports them,
    /// and how many of its lights are on.
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if let Some(c) = self.all.iter().find_map(|e| e.local_c) {
            parts.push(degrees(c));
        }
        if let Some(h) = self.all.iter().find_map(|e| e.humidity) {
            parts.push(format!("{h:.0} %"));
        }
        let lights: Vec<&RoomEndpoint> = self.all.iter().filter(|e| e.is_light()).collect();
        if !lights.is_empty() {
            let on = lights.iter().filter(|e| e.on == Some(true)).count();
            parts.push(format!("{on} of {} on", lights.len()));
        }
        if parts.is_empty() {
            if self.all.is_empty() { "No devices" } else { "Nothing to report" }.to_string()
        } else {
            parts.join(" · ")
        }
    }
}

/// What a gesture on the Rooms tab asks for.
#[derive(Clone, Debug, PartialEq)]
pub enum RoomEvent {
    /// A command for a device.
    Command(RoomCommand),
    /// A tap on a tile's card: open this device.
    Open { node_id: u64, endpoint: u32 },
}

/// A device's command, as MatterService has it.
#[derive(Clone, Debug, PartialEq)]
pub enum RoomCommand {
    OnOff { node_id: u64, endpoint: u32, on: bool },
    /// 1..254.
    Level { node_id: u64, endpoint: u32, level: u32 },
    Setpoint { node_id: u64, endpoint: u32, celsius: f32 },
    /// "Low", "Medium", "High".
    FanMode { node_id: u64, endpoint: u32, mode: String },
}

impl RoomCommand {
    pub fn target(&self) -> (u64, u32) {
        match self {
            RoomCommand::OnOff { node_id, endpoint, .. }
            | RoomCommand::Level { node_id, endpoint, .. }
            | RoomCommand::Setpoint { node_id, endpoint, .. }
            | RoomCommand::FanMode { node_id, endpoint, .. } => (*node_id, *endpoint),
        }
    }
}

/// The Rooms tab's state.
#[derive(Clone, Debug, Default)]
pub struct Rooms {
    /// Every room, in the order the devices first name them.
    pub rooms: Vec<Room>,
    /// The tabs of the first MAX_ROOMS rooms; None with fewer than two (the room's name says it).
    pub tabs: Option<Tabs>,
    /// The commands in flight: (node id, endpoint) and when they went out.
    pending: Vec<((u64, u32), Instant)>,
    /// The device under the finger since its DOWN: the gesture's MOVE and UP go to it even when
    /// a report in between moved its tile to another slot.
    held: Option<(u64, u32)>,
}

impl Rooms {
    /// The chosen room; None while no device is known.
    pub fn selected(&self) -> Option<&Room> {
        self.rooms.get(self.tabs.as_ref().map_or(0, |t| t.selected))
    }

    fn selected_mut(&mut self) -> Option<&mut Room> {
        let i = self.tabs.as_ref().map_or(0, |t| t.selected);
        self.rooms.get_mut(i)
    }

    /// The devices as the bundle reports them now. The chosen room stays chosen while it has
    /// devices; a tile with a command in flight (or under the finger) keeps its control.
    pub fn update(&mut self, endpoints: &[RoomEndpoint], now: Instant) {
        self.pending.retain(|(_, at)| now.duration_since(*at) < PENDING);
        let chosen = self.selected().map(|r| r.name.clone());
        let before = std::mem::take(&mut self.rooms);
        for e in endpoints {
            let name = e.room_name();
            let room = match self.rooms.iter().position(|r| r.name == name) {
                Some(i) => &mut self.rooms[i],
                None => {
                    self.rooms.push(Room { name: name.clone(), ..Default::default() });
                    self.rooms.last_mut().expect("just pushed")
                }
            };
            room.all.push(e.clone());
            if room.devices.len() >= MAX_TILES {
                continue;
            }
            let Some(mut tile) = tile_of(e, &name) else { continue };
            let old = before.iter().flat_map(|r| &r.devices).find(|d| d.device.key() == e.key());
            let mut pending_setpoint = None;
            if let Some(old) = old {
                tile.press = old.tile.press;
                tile.press.enabled = e.online;
                // a command in flight, or the finger on it (its control's press too)
                let busy = self.pending.iter().any(|(k, _)| *k == e.key()) || self.held == Some(e.key()) || old.tile.slider.dragging();
                if busy {
                    (tile.toggle, tile.slider, tile.segmented, tile.value) =
                        (old.tile.toggle, old.tile.slider, old.tile.segmented.clone(), old.tile.value.clone());
                    pending_setpoint = old.pending_setpoint;
                }
            }
            room.devices.push(RoomDevice { device: e.clone(), tile, pending_setpoint });
        }
        let labels: Vec<String> = self.rooms.iter().take(MAX_ROOMS).map(|r| r.name.clone()).collect();
        let same_labels = self.tabs.as_ref().is_some_and(|t| t.labels == labels);
        if !same_labels {
            self.tabs = (labels.len() >= 2).then(|| Tabs::new(labels.clone()));
        }
        if let (Some(tabs), Some(name)) = (self.tabs.as_mut(), chosen) {
            if let Some(i) = labels.iter().position(|l| *l == name) {
                if !same_labels {
                    // a new set of tabs: the room chosen before, without a switch to animate
                    tabs.selected = i;
                }
            }
        }
    }

    /// A tap on room tab `index` (0-based) chooses its room.
    pub fn on_tab(&mut self, index: usize, gesture: Gesture) {
        if let Some(tabs) = self.tabs.as_mut() {
            tabs.on(index, gesture);
        }
    }

    /// A gesture on tile `index` (0-based) of the chosen room: on its card (`part` None) or on
    /// its control. `x`, `y` is where the tile's top left is on the display.
    pub fn on_tile(&mut self, index: usize, part: Option<&str>, gesture: Gesture, x: f32, y: f32) -> Option<RoomEvent> {
        let held = self.held;
        let room = self.selected_mut()?;
        // a DOWN takes the tile in the slot; the rest of the gesture goes to the device it took
        let index = match (gesture, held) {
            (Gesture::Down { .. }, _) | (_, None) => index,
            (_, Some(key)) => room.devices.iter().position(|d| d.device.key() == key)?,
        };
        let d = room.devices.get_mut(index)?;
        let key = d.device.key();
        match gesture {
            Gesture::Down { .. } => self.held = Some(key),
            Gesture::Up { .. } | Gesture::Cancel => self.held = None,
            _ => {}
        }
        let d = self.selected_mut()?.devices.get_mut(index)?;
        let event = d.tile.on_part(part, gesture, x, y)?;
        let (node_id, endpoint) = key;
        let command = match event {
            TileEvent::Opened => return Some(RoomEvent::Open { node_id, endpoint }),
            TileEvent::Toggled(on) => {
                d.tile.value = if on { "On" } else { "Off" }.to_string();
                RoomCommand::OnOff { node_id, endpoint, on }
            }
            TileEvent::Moving(v) => {
                d.tile.value = format!("{} %", v.round());
                return None;
            }
            TileEvent::Level(v) => {
                d.tile.value = format!("{} %", v.round());
                if v < 1.0 {
                    RoomCommand::OnOff { node_id, endpoint, on: false }
                } else {
                    RoomCommand::Level { node_id, endpoint, level: ((v * 254.0 / 100.0).round() as u32).clamp(1, 254) }
                }
            }
            TileEvent::Mode(i) => {
                let label = FAN_MODES.get(i)?;
                d.tile.value = label.to_string();
                let mode = if *label == "Med" { "Medium" } else { label };
                RoomCommand::FanMode { node_id, endpoint, mode: mode.to_string() }
            }
            TileEvent::Step(step) => {
                let (lo, hi) = d.device.setpoint_limits.unwrap_or(SETPOINT);
                // the step in flight, else the device's setpoint
                let now = d.pending_setpoint.or(d.device.setpoint_c).unwrap_or(21.0);
                // whole degrees inside the device's limits; limits closer than a degree hold no
                // whole degree: then the limits themselves
                let (min, max) = if lo.ceil() <= hi.floor() { (lo.ceil(), hi.floor()) } else { (lo, hi) };
                let celsius = (now.round() + f32::from(step)).clamp(min, max);
                d.pending_setpoint = Some(celsius);
                d.tile.value = degrees(celsius);
                RoomCommand::Setpoint { node_id, endpoint, celsius }
            }
        };
        Some(RoomEvent::Command(command))
    }

    /// A command went out: its tile keeps its control until the answer or PENDING.
    pub fn sent(&mut self, target: (u64, u32), now: Instant) {
        self.pending.retain(|(k, _)| *k != target);
        self.pending.push((target, now));
    }

    /// The device answered a command: its tile follows the device again with the next report.
    pub fn answered(&mut self, target: (u64, u32)) {
        self.pending.retain(|(k, _)| *k != target);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn light(node: u64, room: &str, on: bool) -> RoomEndpoint {
        RoomEndpoint { node_id: node, endpoint: 1, device_type: ON_OFF_LIGHT, room: room.to_string(), online: true, on: Some(on), ..Default::default() }
    }

    fn dimmer(node: u64, room: &str, level: f32) -> RoomEndpoint {
        RoomEndpoint { node_id: node, endpoint: 1, device_type: DIMMABLE_LIGHT, room: room.to_string(), online: true, on: Some(level > 0.0), level: Some(level), ..Default::default() }
    }

    fn thermostat(node: u64, room: &str) -> RoomEndpoint {
        RoomEndpoint {
            node_id: node,
            endpoint: 1,
            device_type: THERMOSTAT,
            room: room.to_string(),
            online: true,
            setpoint_c: Some(22.0),
            local_c: Some(21.4),
            setpoint_limits: Some((7.0, 30.0)),
            ..Default::default()
        }
    }

    fn tap(rooms: &mut Rooms, tile: usize, part: Option<&str>) -> Option<RoomEvent> {
        rooms.on_tile(tile, part, Gesture::DOWN, 0.0, 0.0);
        rooms.on_tile(tile, part, Gesture::UP, 0.0, 0.0)
    }

    fn names(rooms: &Rooms) -> Vec<&str> {
        rooms.rooms.iter().map(|r| r.name.as_str()).collect()
    }

    #[test]
    fn a_node_names_its_tile_slot() {
        assert_eq!(tile_index("#rooms/tile-1"), Some(0));
        assert_eq!(tile_index("#rooms/tile-8/#tile/toggle"), Some(7));
        assert_eq!(tile_index("#rooms/tile-9"), None);
        assert_eq!(tile_index("#rooms/tile-0"), None);
        assert_eq!(tile_index("#rooms/tabs/#tabs/tab-1"), None);
        assert_eq!(tile_index("#bedroom/dimmer"), None);
    }

    #[test]
    fn devices_are_grouped_by_the_house_room_and_the_panel_word_without_one() {
        let mut rooms = Rooms::default();
        let devices = [light(1, "Kitchen", true), dimmer(2, "", 40.0), light(3, " Kitchen ", false), thermostat(4, "")];
        rooms.update(&devices, Instant::now());
        assert_eq!(names(&rooms), ["Kitchen", "Bedroom", "Living room"]);
        assert_eq!(rooms.rooms[0].devices.len(), 2);
        assert_eq!(rooms.tabs.as_ref().unwrap().labels, ["Kitchen", "Bedroom", "Living room"]);
        assert_eq!(rooms.selected().unwrap().name, "Kitchen");
    }

    #[test]
    fn tabs_only_from_two_rooms_and_at_most_four() {
        let mut rooms = Rooms::default();
        rooms.update(&[light(1, "Hall", true)], Instant::now());
        assert!(rooms.tabs.is_none());
        assert_eq!(rooms.selected().unwrap().name, "Hall");
        let six: Vec<_> = (1..=6).map(|i| light(i, &format!("Room {i}"), false)).collect();
        rooms.update(&six, Instant::now());
        assert_eq!(rooms.tabs.as_ref().unwrap().labels.len(), MAX_ROOMS);
        assert_eq!(rooms.rooms.len(), 6);
        rooms.update(&[], Instant::now());
        assert!(rooms.selected().is_none() && rooms.tabs.is_none());
    }

    #[test]
    fn a_room_shows_at_most_eight_tiles_and_sensors_have_none() {
        let mut rooms = Rooms::default();
        let mut devices: Vec<_> = (1..=10).map(|i| light(i, "Hall", false)).collect();
        devices.push(RoomEndpoint { node_id: 20, endpoint: 2, device_type: HUMIDITY_SENSOR, room: "Hall".into(), online: true, humidity: Some(46.0), ..Default::default() });
        rooms.update(&devices, Instant::now());
        let hall = rooms.selected().unwrap();
        assert_eq!((hall.devices.len(), hall.all.len()), (MAX_TILES, 11));
        assert_eq!(hall.summary(), "46 % · 0 of 10 on");
    }

    #[test]
    fn the_summary_reads_temperature_humidity_and_lights() {
        let room = Room { all: vec![thermostat(1, ""), light(2, "", true), dimmer(3, "", 0.0)], ..Default::default() };
        assert_eq!(room.summary(), "21° · 1 of 2 on");
        assert_eq!(Room::default().summary(), "No devices");
    }

    #[test]
    fn the_chosen_room_stays_chosen_when_the_devices_change() {
        let mut rooms = Rooms::default();
        rooms.update(&[light(1, "A", true), light(2, "B", true)], Instant::now());
        rooms.on_tab(1, Gesture::DOWN);
        rooms.on_tab(1, Gesture::UP);
        assert_eq!(rooms.selected().unwrap().name, "B");
        // a third room comes: B stays chosen
        rooms.update(&[light(3, "C", true), light(1, "A", true), light(2, "B", true)], Instant::now());
        assert_eq!(rooms.selected().unwrap().name, "B");
    }

    #[test]
    fn tile_controls_give_the_device_commands() {
        let mut rooms = Rooms::default();
        let fan = RoomEndpoint { node_id: 5, endpoint: 1, device_type: FAN, room: "A".into(), online: true, fan_mode: Some("Low".into()), ..Default::default() };
        rooms.update(&[light(1, "A", false), thermostat(4, "A"), fan], Instant::now());
        assert_eq!(tap(&mut rooms, 0, Some("#tile/toggle")), Some(RoomEvent::Command(RoomCommand::OnOff { node_id: 1, endpoint: 1, on: true })));
        assert_eq!(tap(&mut rooms, 1, Some("#tile/plus")), Some(RoomEvent::Command(RoomCommand::Setpoint { node_id: 4, endpoint: 1, celsius: 23.0 })));
        assert_eq!(rooms.selected().unwrap().devices[1].tile.value, "23°");
        assert_eq!(tap(&mut rooms, 2, Some("#segmented/segment-2")), Some(RoomEvent::Command(RoomCommand::FanMode { node_id: 5, endpoint: 1, mode: "Medium".into() })));
        assert_eq!(tap(&mut rooms, 0, None), Some(RoomEvent::Open { node_id: 1, endpoint: 1 }));
    }

    #[test]
    fn the_setpoint_stays_inside_narrow_limits() {
        let mut rooms = Rooms::default();
        let mut t = thermostat(4, "A");
        (t.setpoint_c, t.setpoint_limits) = (Some(21.5), Some((21.2, 21.8)));
        rooms.update(&[t], Instant::now());
        let Some(RoomEvent::Command(RoomCommand::Setpoint { celsius, .. })) = tap(&mut rooms, 0, Some("#tile/plus")) else { panic!("a setpoint") };
        assert_eq!(celsius, 21.8);
        let mut rooms = Rooms::default();
        let mut t = thermostat(4, "A");
        (t.setpoint_c, t.setpoint_limits) = (Some(21.5), Some((21.2, 21.8)));
        rooms.update(&[t], Instant::now());
        let Some(RoomEvent::Command(RoomCommand::Setpoint { celsius, .. })) = tap(&mut rooms, 0, Some("#tile/minus")) else { panic!("a setpoint") };
        assert_eq!(celsius, 21.2);
    }

    #[test]
    fn two_quick_steps_during_a_pending_command_give_two_steps() {
        let mut rooms = Rooms::default();
        let t0 = Instant::now();
        rooms.update(&[thermostat(4, "A")], t0);
        let step = |rooms: &mut Rooms| match tap(rooms, 0, Some("#tile/plus")) {
            Some(RoomEvent::Command(c @ RoomCommand::Setpoint { .. })) => c,
            other => panic!("a setpoint, not {other:?}"),
        };
        let first = step(&mut rooms);
        rooms.sent(first.target(), t0);
        // the device still reports 22 while the first step is in flight
        rooms.update(&[thermostat(4, "A")], t0 + Duration::from_secs(1));
        let second = step(&mut rooms);
        assert_eq!((first, second), (
            RoomCommand::Setpoint { node_id: 4, endpoint: 1, celsius: 23.0 },
            RoomCommand::Setpoint { node_id: 4, endpoint: 1, celsius: 24.0 },
        ));
        // answered: the next step goes on from what the device reports
        rooms.answered((4, 1));
        rooms.update(&[thermostat(4, "A")], t0 + Duration::from_secs(2));
        assert_eq!(step(&mut rooms), RoomCommand::Setpoint { node_id: 4, endpoint: 1, celsius: 23.0 });
    }

    #[test]
    fn a_report_between_down_and_up_does_not_send_to_another_device() {
        let mut rooms = Rooms::default();
        rooms.update(&[light(1, "A", false), light(2, "A", false)], Instant::now());
        assert_eq!(rooms.on_tile(1, Some("#tile/toggle"), Gesture::DOWN, 0.0, 0.0), None);
        // a report that puts device 2 in the first slot
        rooms.update(&[light(2, "A", false), light(1, "A", false)], Instant::now());
        // the UP lands on slot 2 (device 1 now): the toggle of device 2 gets it
        assert_eq!(
            rooms.on_tile(1, Some("#tile/toggle"), Gesture::UP, 0.0, 0.0),
            Some(RoomEvent::Command(RoomCommand::OnOff { node_id: 2, endpoint: 1, on: true }))
        );
    }

    #[test]
    fn an_offline_device_takes_no_taps() {
        let mut rooms = Rooms::default();
        let mut off = light(1, "A", false);
        off.online = false;
        rooms.update(&[off], Instant::now());
        assert_eq!(rooms.selected().unwrap().devices[0].tile.subtitle, "Offline");
        assert_eq!(tap(&mut rooms, 0, Some("#tile/toggle")), None);
    }

    #[test]
    fn a_tile_with_a_command_in_flight_keeps_its_control_until_the_answer() {
        let mut rooms = Rooms::default();
        let t0 = Instant::now();
        rooms.update(&[light(1, "A", false)], t0);
        let Some(RoomEvent::Command(c)) = tap(&mut rooms, 0, Some("#tile/toggle")) else { panic!("a command") };
        rooms.sent(c.target(), t0);
        // the next report still says off: the tile stays on
        rooms.update(&[light(1, "A", false)], t0 + Duration::from_secs(2));
        assert!(rooms.selected().unwrap().devices[0].tile.toggle.value);
        // answered: the tile follows the device again
        rooms.answered(c.target());
        rooms.update(&[light(1, "A", false)], t0 + Duration::from_secs(4));
        assert!(!rooms.selected().unwrap().devices[0].tile.toggle.value);
        // without an answer PENDING ends the wait
        let Some(RoomEvent::Command(c)) = tap(&mut rooms, 0, Some("#tile/toggle")) else { panic!("a command") };
        rooms.sent(c.target(), t0);
        rooms.update(&[light(1, "A", false)], t0 + PENDING + Duration::from_secs(1));
        assert!(!rooms.selected().unwrap().devices[0].tile.toggle.value);
    }

    #[test]
    fn a_dimmer_released_low_switches_off_else_moves_to_its_level() {
        let mut rooms = Rooms::default();
        rooms.update(&[dimmer(2, "A", 40.0)], Instant::now());
        assert_eq!(rooms.selected().unwrap().devices[0].tile.value, "40 %");
        let up = |x: f32| Gesture::Up { x, y: 0.0, inside: true, velocity: 0.0, velocity_x: 0.0 };
        let slide = |rooms: &mut Rooms, x: f32| {
            assert_eq!(rooms.on_tile(0, Some("#tile/slider"), Gesture::down(x, 0.0), 0.0, 0.0), None);
            // under the finger a report does not move the thumb
            rooms.update(&[dimmer(2, "A", 40.0)], Instant::now());
            rooms.on_tile(0, Some("#tile/slider"), up(x), 0.0, 0.0)
        };
        assert_eq!(slide(&mut rooms, 1000.0), Some(RoomEvent::Command(RoomCommand::Level { node_id: 2, endpoint: 1, level: 254 })));
        assert_eq!(rooms.selected().unwrap().devices[0].tile.value, "100 %");
        assert_eq!(slide(&mut rooms, 0.0), Some(RoomEvent::Command(RoomCommand::OnOff { node_id: 2, endpoint: 1, on: false })));
    }
}
