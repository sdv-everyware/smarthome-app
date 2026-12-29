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

//! The sheet of a routine (design/routine-patch.js #routine): "+ Add" opens it empty, a tap on a
//! routine's row with that routine. One form: when it runs, what it does (one action, a second
//! optional), its name. A field with a choice opens a page with the choices, as the settings'
//! time zone; the name is typed on the screen's keyboard.
//!
//! The choices come from the house: only triggers a sensor of the house can give, only its
//! devices, only what the device can do. A routine that holds something else (its sensor is
//! gone, a level the list does not have) keeps it until the user picks another. The bundle has
//! the last word: what it refuses is shown in the sheet, which stays open.
//!
//! The module needs neither harry nor the binder: actions.rs sends the commands it returns.

use crate::automations::{capital, command, device, device_name, endpoint_name, minute_text, number, target_text, what_text};
use crate::rooms::{self, RoomEndpoint};
use everyware_catalog::automations::automation_action::What;
use everyware_catalog::automations::automation_trigger::When;
use everyware_catalog::automations::{
    AutomationAction, AutomationDevice, AutomationKind, AutomationOpened, AutomationQuantity, AutomationRule, AutomationSunset, AutomationTarget, AutomationThreshold, AutomationTrigger, HousePresence,
};
use everyware_catalog::automations_service::automations_command::Command;
use everyware_catalog::automations_service::{AutomationsCommand, AutomationsCreateRule, AutomationsDeleteRule, AutomationsUpdateRule};
use everyware_ui_core::button::{Button, ButtonEvent, ButtonKind};
use everyware_ui_core::form::{Form, FormEvent};
use everyware_ui_core::gesture::Gesture;
use everyware_ui_core::input_field::InputField;
use everyware_ui_core::keyboard::Keyboard;
use everyware_ui_core::list_item::{ListItem, ListItemEvent, ListItemKind, ListItemLines, ListItemSize};
use everyware_ui_core::list_view::{ListEvent, ListView};
use everyware_ui_core::screens::Pages;
use everyware_ui_core::sheet::Layout;
use everyware_ui_core::tone::Tone;
use std::time::Instant;

/// The sheet's layout in the design (a dialog).
pub const ROUTINE_LAYOUT: Layout = Layout::Dialog;
/// The sheet's pages in the design's order: the form, the choices of a field.
pub const PAGE_FORM: usize = 0;
pub const PAGE_CHOICES: usize = 1;
/// The actions the form shows; a routine may have more (another client made it): they stay.
pub const ACTIONS: usize = 2;
/// The choices' rows: 72 high, 8 between them.
const CHOICE_PITCH: f32 = 80.0;
/// Rows above the chosen one when the choices open.
const CHOICES_ABOVE: usize = 2;
/// The longest name of a routine, in bytes of UTF-8 (the catalog's AutomationRule.name).
const NAME_MAX_BYTES: usize = 32;
/// The bundle's bounds of a setpoint; the device's own limits narrow them.
const HEATING_C: (f32, f32) = (5.0, 35.0);

/// A field of the form with a choice, by its slot (#routine/<name>).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    /// What starts it.
    When,
    /// The time, the limit or the presence.
    Value,
    /// Which sensor.
    Sensor,
    /// The device of an action, and what it is told.
    Device(usize),
    Action(usize),
}

impl Field {
    /// Every field, in the design's order.
    pub const ALL: [Field; 7] = [Field::When, Field::Value, Field::Sensor, Field::Device(0), Field::Action(0), Field::Device(1), Field::Action(1)];

    /// Its slot's name in the design.
    pub fn node(self) -> &'static str {
        match self {
            Field::When => "#routine/when",
            Field::Value => "#routine/value",
            Field::Sensor => "#routine/sensor",
            Field::Device(0) => "#routine/device-1",
            Field::Action(0) => "#routine/action-1",
            Field::Device(_) => "#routine/device-2",
            Field::Action(_) => "#routine/action-2",
        }
    }
}

/// What a choice sets.
#[derive(Clone, Debug, PartialEq)]
enum Choice {
    /// A kind of trigger with the value it starts with, and whether only after sunset.
    Kind(When, bool),
    /// The trigger with another value or sensor.
    When(When),
    /// The device of action i; None takes the action away.
    Device(usize, Option<AutomationTarget>),
    Action(usize, What),
}

/// An action of the form: its device and, once chosen, what it is told.
#[derive(Clone, Debug, Default, PartialEq)]
struct Step {
    target: Option<AutomationTarget>,
    what: Option<What>,
}

/// The sheet: closed, or open on a new routine or one of the house's.
#[derive(Clone, Debug)]
pub struct RoutineSheet {
    /// The library's form: the sheet, the name's field and its focus.
    pub form: Form,
    pub pages: Pages,
    /// The fields with a choice (Field::ALL's order), their labels and what is chosen.
    fields: [ListItem; 7],
    pub back: Button,
    pub choices: ListView,
    pub choices_title: String,
    options: Vec<Choice>,
    pub cancel: Button,
    pub save: Button,
    pub delete: Button,
    /// "+ Add" on the Automations screen.
    pub add: Button,
    /// Why the bundle refused, or what the form holds back; empty: nothing.
    pub message: String,
    /// The routine it was opened with; None for a new one.
    base: Option<AutomationRule>,
    when: Option<When>,
    only_dark: bool,
    steps: [Step; ACTIONS],
    /// Delete was tapped once: the next tap deletes.
    sure: bool,
    /// What the sheet waits for ("create", "update", "delete"), the number of its command once it
    /// went out, and since when.
    pending: Option<(&'static str, u32, Instant)>,
    list_h: f32,
}

impl Default for RoutineSheet {
    fn default() -> Self {
        let button = Button::new;
        RoutineSheet {
            form: Form::new(ROUTINE_LAYOUT, [("#routine/name", InputField::new("Name", ""))]),
            pages: Pages::default(),
            fields: std::array::from_fn(|_| ListItem::new(ListItemKind::Chevron, "", "").lines(ListItemLines::Two).size(ListItemSize::Column)),
            back: button(ButtonKind::Ghost, "‹ Back").compact(),
            choices: ListView::new([], 0.0, CHOICE_PITCH),
            choices_title: String::new(),
            options: Vec::new(),
            cancel: button(ButtonKind::Secondary, "Cancel"),
            save: button(ButtonKind::Primary, "Save"),
            delete: button(ButtonKind::Ghost, "Delete").tone(Tone::Error),
            add: button(ButtonKind::Ghost, "+ Add").compact(),
            message: String::new(),
            base: None,
            when: None,
            only_dark: false,
            steps: Default::default(),
            sure: false,
            pending: None,
            list_h: 0.0,
        }
    }
}

impl RoutineSheet {
    /// Takes the height of the choices' slot (0 in a design without the sheet).
    pub fn resize(&mut self, height: f32) {
        self.list_h = height;
        self.choices = ListView::new(self.choices.rows().to_vec(), height, CHOICE_PITCH);
    }

    /// Opens on a routine of the house, or empty for a new one.
    pub fn open(&mut self, rule: Option<&AutomationRule>, devices: &[RoomEndpoint], hour24: bool) {
        let kept = (self.add.clone(), self.list_h, self.form.clone());
        *self = RoutineSheet { add: kept.0, list_h: kept.1, form: kept.2, ..Default::default() };
        self.form.clear();
        self.form.field_mut(0).helper = "Without a name it goes by its trigger".to_string();
        if let Some(rule) = rule {
            self.form.field_mut(0).text = rule.name.clone();
            self.when = rule.trigger.as_ref().and_then(|t| t.when.clone());
            self.only_dark = rule.only_dark;
            for (step, a) in self.steps.iter_mut().zip(&rule.actions) {
                *step = Step { target: a.target.as_ref().cloned(), what: a.what.clone() };
            }
            match rule.actions.len().saturating_sub(ACTIONS) {
                0 => {}
                1 => self.message = "One more action stays as it is".to_string(),
                n => self.message = format!("{n} more actions stay as they are"),
            }
        }
        self.base = rule.cloned();
        self.form.open();
        self.show(devices, hour24);
    }

    pub fn is_open(&self) -> bool {
        self.form.is_open()
    }

    pub fn close(&mut self) {
        self.form.close();
        self.pending = None;
    }

    /// Whether it is open on a routine of the house: Delete shows.
    pub fn is_edit(&self) -> bool {
        self.base.is_some()
    }

    pub fn title(&self) -> &'static str {
        if self.is_edit() { "Routine" } else { "New routine" }
    }

    /// The fields' rows, each with whether it shows: a trigger may have no such part (sunset has
    /// no value).
    pub fn fields(&self) -> impl Iterator<Item = (Field, &ListItem, bool)> {
        Field::ALL.into_iter().zip(&self.fields).map(|(field, row)| {
            let shown = match field {
                Field::Value => matches!(self.when, Some(When::AtMinute(_) | When::Threshold(_) | When::Presence(_))),
                Field::Sensor => matches!(self.when, Some(When::Threshold(_) | When::Opened(_))),
                _ => true,
            };
            (field, row, shown)
        })
    }

    /// The routine the form holds; None while something is missing.
    pub fn rule(&self) -> Option<AutomationRule> {
        let when = self.when.clone()?;
        let mut rule = self.base.clone().unwrap_or_else(|| AutomationRule { enabled: true, ..Default::default() });
        rule.name = self.form.field(0).text.trim().to_string();
        rule.only_dark = self.only_dark;
        rule.trigger = Some(AutomationTrigger { when: Some(when), ..Default::default() }).into();
        let more = rule.actions.split_off(rule.actions.len().min(ACTIONS));
        rule.actions = Vec::new();
        for (i, step) in self.steps.iter().enumerate() {
            match (&step.target, &step.what) {
                (Some(target), Some(what)) => rule.actions.push(AutomationAction { target: Some(target.clone()).into(), what: Some(what.clone()), ..Default::default() }),
                // only the second may be left out, as a whole
                (None, _) if i > 0 => {}
                _ => return None,
            }
        }
        rule.actions.extend(more);
        Some(rule)
    }

    /// The bundle's answer to the command with this number: when the sheet waits for it, done
    /// closes it and a refusal shows why. An answer to a sheet that was closed meanwhile is none
    /// of the next one's.
    pub fn answered(&mut self, request: u32, ok: bool, error: &str) {
        if self.pending.is_none_or(|(_, r, _)| r != request) {
            return;
        }
        if ok {
            self.close();
        } else {
            self.refused(&capital(error));
        }
    }

    /// The command went out under this number, or not (the house's bundles are away).
    pub fn sent(&mut self, request: u32, went_out: bool) {
        match &mut self.pending {
            Some((_, r, _)) if went_out => *r = request,
            _ => self.refused("The house is not connected"),
        }
    }

    fn refused(&mut self, why: &str) {
        self.pending = None;
        self.sure = false;
        self.message = if why.is_empty() { "The house refused it".to_string() } else { why.to_string() };
        self.follow_buttons();
    }

    /// After every action: the devices' names, the clock's format and the routine's switch as the
    /// bundle has it now (`rule`), which the form does not show; an answer that does not come ends
    /// the wait.
    pub fn follow(&mut self, rule: Option<&AutomationRule>, devices: &[RoomEndpoint], hour24: bool, now: Instant) {
        if !self.is_open() {
            return;
        }
        if let (Some(base), Some(rule)) = (self.base.as_mut(), rule) {
            base.enabled = rule.enabled;
        }
        if self.pending.is_some_and(|(_, _, at)| now.saturating_duration_since(at) >= rooms::PENDING) {
            self.refused("The house did not answer");
        }
        self.show(devices, hour24);
    }

    /// A gesture while the sheet is open. The command goes to the bundle; the sheet waits for
    /// its answer.
    pub fn on(&mut self, node: &str, gesture: Gesture, now: Instant, keyboard: &mut Keyboard, devices: &[RoomEndpoint], hour24: bool) -> Option<AutomationsCommand> {
        let tapped = matches!(gesture, Gesture::Up { inside: true, .. });
        // anything but Delete itself takes back the first tap on it
        if tapped && node != "#routine/delete" {
            self.sure = false;
        }
        if node == "#routine/scrim" {
            if tapped {
                // a tap beside the card closes the keyboard first, then the sheet
                if self.form.focused().is_some() { self.form.blur() } else { self.close() }
            }
            return None;
        }
        if let Some(event) = self.form.on(node, gesture, now, keyboard) {
            match event {
                FormEvent::Edited(_) => fit(&mut self.form.field_mut(0).text, NAME_MAX_BYTES),
                FormEvent::Submitted(_) => self.form.blur(),
                FormEvent::Focused(_) => {}
            }
            return None;
        }
        if node == "#routine/cancel" {
            if self.cancel.on(gesture) == Some(ButtonEvent::Clicked) {
                self.close();
            }
            return None;
        }
        // while the bundle decides nothing else changes
        if self.pending.is_some() {
            return None;
        }
        if let Some(i) = Field::ALL.iter().position(|f| f.node() == node) {
            if self.fields[i].on(gesture) == Some(ListItemEvent::Clicked) {
                self.form.blur();
                self.choose(Field::ALL[i], devices, hour24);
            }
            return None;
        }
        if let Some(rest) = node.strip_prefix("#routine/choices").filter(|r| r.is_empty() || r.starts_with('/')) {
            let row = rest.strip_prefix('/').and_then(|r| r.parse().ok());
            if let Some(ListEvent::Chosen(row)) = self.choices.on(row, gesture, now) {
                if let Some(choice) = self.options.get(row).cloned() {
                    self.take(choice, devices);
                    self.pages.show(PAGE_FORM);
                    self.show(devices, hour24);
                }
            }
            return None;
        }
        match node {
            "#routine/back" => {
                if self.back.on(gesture) == Some(ButtonEvent::Clicked) {
                    self.pages.show(PAGE_FORM);
                }
                None
            }
            "#routine/save" => {
                let rule = self.rule()?;
                (self.save.on(gesture) == Some(ButtonEvent::Clicked)).then(|| {
                    self.form.blur();
                    if self.is_edit() {
                        self.wait("update", now);
                        command(Command::UpdateRule(AutomationsUpdateRule { rule: Some(rule).into(), ..Default::default() }))
                    } else {
                        self.wait("create", now);
                        command(Command::CreateRule(AutomationsCreateRule { rule: Some(rule).into(), ..Default::default() }))
                    }
                })
            }
            "#routine/delete" => {
                let id = self.base.as_ref()?.id;
                if self.delete.on(gesture) != Some(ButtonEvent::Clicked) {
                    return None;
                }
                if !self.sure {
                    self.sure = true;
                    self.follow_buttons();
                    return None;
                }
                self.wait("delete", now);
                Some(command(Command::DeleteRule(AutomationsDeleteRule { id, ..Default::default() })))
            }
            _ => None,
        }
    }

    /// The routine the sheet is open on.
    pub fn id(&self) -> Option<u32> {
        self.base.as_ref().map(|r| r.id)
    }

    fn wait(&mut self, what: &'static str, now: Instant) {
        self.pending = Some((what, 0, now));
        self.message.clear();
        self.sure = false;
        self.follow_buttons();
    }

    fn follow_buttons(&mut self) {
        let ready = self.pending.is_none() && self.rule().is_some();
        if self.save.press.enabled != ready {
            self.save.press.set_enabled(ready);
        }
        self.save.label = if matches!(self.pending, Some(("create" | "update", ..))) { "Saving…" } else { "Save" }.to_string();
        self.delete.label = if self.sure { "Really delete?" } else { "Delete" }.to_string();
    }

    /// The fields say what the form holds; a row keeps the finger on it.
    fn show(&mut self, devices: &[RoomEndpoint], hour24: bool) {
        for (i, field) in Field::ALL.into_iter().enumerate() {
            let (label, value, enabled) = self.field_texts(field, devices, hour24);
            let row = &mut self.fields[i];
            (row.title, row.subtitle) = (label.to_string(), value);
            if row.press.enabled != enabled {
                row.press.set_enabled(enabled);
            }
        }
        self.follow_buttons();
    }

    /// A field's label, what is chosen, and whether it can be chosen now.
    fn field_texts(&self, field: Field, devices: &[RoomEndpoint], hour24: bool) -> (&'static str, String, bool) {
        let choose = || "Choose".to_string();
        match field {
            Field::When => ("When", self.when.as_ref().map_or_else(choose, |w| when_kind(w, self.only_dark).to_string()), true),
            Field::Value => match &self.when {
                Some(When::AtMinute(m)) => ("Time", minute_text(*m, hour24), true),
                Some(When::Threshold(t)) => ("Limit", limit_text(t), true),
                Some(When::Presence(p)) => ("Becomes", presence_text(p.enum_value().unwrap_or_default()).to_string(), true),
                _ => ("Value", String::new(), false),
            },
            Field::Sensor => {
                let named = |d: Option<&AutomationDevice>, any: &str| d.map_or_else(|| any.to_string(), |d| device_name(d, devices).unwrap_or_else(|| "Missing device".to_string()));
                match &self.when {
                    Some(When::Threshold(t)) => ("Sensor", named(t.device.as_ref(), "Any sensor"), true),
                    Some(When::Opened(o)) => ("Sensor", named(o.device.as_ref(), "Any door or window"), true),
                    _ => ("Sensor", String::new(), false),
                }
            }
            Field::Device(i) => {
                let none = if i == 0 { "Choose" } else { "Nothing more" };
                let value = self.steps[i].target.as_ref().map_or_else(|| none.to_string(), |t| target_text(Some(t), devices, false));
                (if i == 0 { "Do" } else { "And" }, value, true)
            }
            Field::Action(i) => {
                let step = &self.steps[i];
                ("What", step.what.as_ref().map_or_else(choose, |w| capital(&what_text(w))), step.target.is_some())
            }
        }
    }

    /// Opens the choices of a field, the chosen one in sight.
    fn choose(&mut self, field: Field, devices: &[RoomEndpoint], hour24: bool) {
        let (title, options, chosen) = self.options_of(field, devices, hour24);
        let rows = options.iter().map(|(text, _)| ListItem::new(ListItemKind::Plain, text.clone(), "").lines(ListItemLines::One).wide());
        let mut list = ListView::new(rows.enumerate().map(|(i, r)| r.id(i.to_string())).collect::<Vec<_>>(), self.list_h, CHOICE_PITCH);
        list.select(chosen);
        list.scroll_to(chosen.unwrap_or(0).saturating_sub(CHOICES_ABOVE));
        self.choices = list;
        self.choices_title = title.to_string();
        self.options = options.into_iter().map(|(_, c)| c).collect();
        self.pages.show(PAGE_CHOICES);
    }

    /// The choices of a field with their texts, and the one that holds now.
    fn options_of(&self, field: Field, devices: &[RoomEndpoint], hour24: bool) -> (&'static str, Vec<(String, Choice)>, Option<usize>) {
        match field {
            Field::When => {
                let options: Vec<_> = triggers(devices).into_iter().map(|(w, dark)| (when_kind(&w, dark).to_string(), Choice::Kind(w, dark))).collect();
                let now = self.when.as_ref().map(|w| when_kind(w, self.only_dark));
                let chosen = options.iter().position(|(text, _)| now == Some(text.as_str()));
                ("When", options, chosen)
            }
            Field::Value => {
                let (title, mut values): (_, Vec<When>) = match &self.when {
                    Some(When::AtMinute(_)) => ("Time", (0..24 * 60).step_by(15).map(When::AtMinute).collect()),
                    Some(When::Threshold(t)) => {
                        let limits: Vec<f32> = match t.quantity.enum_value() {
                            Ok(AutomationQuantity::AUTOMATION_HUMIDITY) => (4..=18).map(|v| (v * 5) as f32).collect(),
                            _ => (-10..=40).map(|v| v as f32).collect(),
                        };
                        ("Limit", limits.into_iter().map(|limit| When::Threshold(AutomationThreshold { limit, ..t.clone() })).collect())
                    }
                    Some(When::Presence(_)) => ("Becomes", crate::automations::PRESENCES.map(|p| When::Presence(p.into())).to_vec()),
                    _ => return ("", Vec::new(), None),
                };
                keep(&mut values, self.when.as_ref(), order_of);
                let chosen = values.iter().position(|w| Some(w) == self.when.as_ref());
                let text = |w: &When| match w {
                    When::AtMinute(m) => minute_text(*m, hour24),
                    When::Threshold(t) => limit_text(t),
                    When::Presence(p) => presence_text(p.enum_value().unwrap_or_default()).to_string(),
                    _ => String::new(),
                };
                (title, values.into_iter().map(|w| (text(&w), Choice::When(w))).collect(), chosen)
            }
            Field::Sensor => {
                let Some(when) = &self.when else { return ("", Vec::new(), None) };
                let any = if matches!(when, When::Opened(_)) { "Any door or window" } else { "Any sensor" };
                let mut options = vec![(any.to_string(), with_sensor(when, None))];
                options.extend(devices.iter().filter(|e| senses(when, e)).map(|e| (endpoint_name(e), with_sensor(when, Some(device(e.key()))))));
                let chosen = options.iter().position(|(_, w)| w == when);
                ("Sensor", options.into_iter().map(|(text, w)| (text, Choice::When(w))).collect(), chosen)
            }
            Field::Device(i) => {
                let mut targets: Vec<Option<AutomationTarget>> = Vec::new();
                // the first action has to be there
                if i > 0 {
                    targets.push(None);
                }
                targets.extend(targets_of(devices).into_iter().map(Some));
                let now = &self.steps[i].target;
                let text = |t: &Option<AutomationTarget>| t.as_ref().map_or_else(|| "Nothing more".to_string(), |t| target_text(Some(t), devices, false));
                let chosen = targets.iter().position(|t| t == now);
                (if i == 0 { "Do" } else { "And" }, targets.into_iter().map(|t| (text(&t), Choice::Device(i, t))).collect(), chosen)
            }
            Field::Action(i) => {
                let step = &self.steps[i];
                let mut whats = step.target.as_ref().map(|t| whats_of(t, devices)).unwrap_or_default();
                keep(&mut whats, step.what.as_ref(), |_| None);
                let chosen = whats.iter().position(|w| Some(w) == step.what.as_ref());
                ("What", whats.into_iter().map(|w| (capital(&what_text(&w)), Choice::Action(i, w))).collect(), chosen)
            }
        }
    }

    fn take(&mut self, choice: Choice, devices: &[RoomEndpoint]) {
        self.message.clear();
        match choice {
            Choice::Kind(when, dark) => {
                // the same kind chosen again keeps its value and its sensor
                if self.when.as_ref().is_none_or(|w| when_kind(w, self.only_dark) != when_kind(&when, dark)) {
                    (self.when, self.only_dark) = (Some(when), dark);
                }
            }
            Choice::When(when) => self.when = Some(when),
            Choice::Device(i, target) => {
                let step = &mut self.steps[i];
                // what the new device cannot do is chosen again
                let whats = target.as_ref().map(|t| whats_of(t, devices)).unwrap_or_default();
                step.what = step.what.take().filter(|w| whats.contains(w));
                step.target = target;
            }
            Choice::Action(i, what) => self.steps[i].what = Some(what),
        }
    }
}

/// Puts what is chosen into the values when the list does not have it: at its place in their
/// order, else first.
fn keep<T: Clone + PartialEq>(values: &mut Vec<T>, chosen: Option<&T>, order: impl Fn(&T) -> Option<f32>) {
    let Some(chosen) = chosen.filter(|c| !values.contains(c)) else { return };
    let at = order(chosen).and_then(|c| values.iter().position(|v| order(v).is_some_and(|v| v > c)));
    let at = at.unwrap_or(if order(chosen).is_some() { values.len() } else { 0 });
    values.insert(at, chosen.clone());
}

/// Where a trigger's value stands in its list.
fn order_of(when: &When) -> Option<f32> {
    match when {
        When::AtMinute(m) => Some(*m as f32),
        When::Threshold(t) => Some(t.limit),
        _ => None,
    }
}

/// The triggers the house can give, each with the value it starts with: a sensor's only while
/// the house has such a sensor.
fn triggers(devices: &[RoomEndpoint]) -> Vec<(When, bool)> {
    let threshold = |quantity: AutomationQuantity, above, limit| When::Threshold(AutomationThreshold { quantity: quantity.into(), above, limit, ..Default::default() });
    let all = [
        (When::AtMinute(7 * 60), false),
        (When::Sunset(AutomationSunset::new()), false),
        (When::Presence(HousePresence::HOUSE_AWAY.into()), false),
        (When::Opened(AutomationOpened::new()), false),
        (When::Opened(AutomationOpened::new()), true),
        (threshold(AutomationQuantity::AUTOMATION_HUMIDITY, true, 60.0), false),
        (threshold(AutomationQuantity::AUTOMATION_HUMIDITY, false, 30.0), false),
        (threshold(AutomationQuantity::AUTOMATION_TEMPERATURE, true, 25.0), false),
        (threshold(AutomationQuantity::AUTOMATION_TEMPERATURE, false, 18.0), false),
    ];
    all.into_iter().filter(|(w, _)| !matches!(w, When::Opened(_) | When::Threshold(_)) || devices.iter().any(|e| senses(w, e))).collect()
}

/// Whether a device can start this trigger.
fn senses(when: &When, e: &RoomEndpoint) -> bool {
    match when {
        When::Opened(_) => e.device_type == rooms::CONTACT_SENSOR,
        When::Threshold(t) => match t.quantity.enum_value() {
            Ok(AutomationQuantity::AUTOMATION_HUMIDITY) => e.humidity.is_some() || e.device_type == rooms::HUMIDITY_SENSOR,
            Ok(AutomationQuantity::AUTOMATION_TEMPERATURE) => e.temperature_c.is_some() || e.local_c.is_some() || e.device_type == rooms::TEMPERATURE_SENSOR,
            _ => false,
        },
        _ => false,
    }
}

fn with_sensor(when: &When, sensor: Option<AutomationDevice>) -> When {
    match when {
        When::Threshold(t) => When::Threshold(AutomationThreshold { device: sensor.into(), ..t.clone() }),
        When::Opened(o) => When::Opened(AutomationOpened { device: sensor.into(), ..o.clone() }),
        other => other.clone(),
    }
}

/// The kind of a trigger, as the list of kinds has it.
fn when_kind(when: &When, dark: bool) -> &'static str {
    match when {
        When::AtMinute(_) => "At a time",
        When::Sunset(_) => "At sunset",
        When::Presence(_) => "Presence changes",
        When::Opened(_) if dark => "A door or window opens after sunset",
        When::Opened(_) => "A door or window opens",
        When::Threshold(t) => match (t.quantity.enum_value(), t.above) {
            (Ok(AutomationQuantity::AUTOMATION_HUMIDITY), true) => "Humidity over",
            (Ok(AutomationQuantity::AUTOMATION_HUMIDITY), false) => "Humidity under",
            (_, true) => "Temperature over",
            (_, false) => "Temperature under",
        },
        _ => "Another trigger",
    }
}

fn limit_text(t: &AutomationThreshold) -> String {
    let unit = if t.quantity.enum_value() == Ok(AutomationQuantity::AUTOMATION_HUMIDITY) { " %" } else { "°" };
    format!("{}{unit}", number(t.limit))
}

fn presence_text(p: HousePresence) -> &'static str {
    match p {
        HousePresence::HOUSE_AT_HOME => "At home",
        HousePresence::HOUSE_AWAY => "Away",
        HousePresence::HOUSE_ASLEEP => "Asleep",
        _ => "Choose",
    }
}

/// The kind of devices an action can name.
fn kind_of(device_type: u32) -> Option<AutomationKind> {
    match device_type {
        rooms::ON_OFF_LIGHT | rooms::DIMMABLE_LIGHT => Some(AutomationKind::AUTOMATION_LIGHT),
        rooms::PLUG => Some(AutomationKind::AUTOMATION_PLUG),
        rooms::THERMOSTAT => Some(AutomationKind::AUTOMATION_THERMOSTAT),
        rooms::FAN => Some(AutomationKind::AUTOMATION_FAN),
        rooms::WINDOW_COVERING => Some(AutomationKind::AUTOMATION_COVER),
        _ => None,
    }
}

/// What an action can be for: every kind of device the house has as a whole, then each device.
fn targets_of(devices: &[RoomEndpoint]) -> Vec<AutomationTarget> {
    let mut kinds: Vec<AutomationKind> = Vec::new();
    for kind in devices.iter().filter_map(|e| kind_of(e.device_type)) {
        if !kinds.contains(&kind) {
            kinds.push(kind);
        }
    }
    let whole = kinds.into_iter().map(|k| AutomationTarget { kind: k.into(), ..Default::default() });
    let each = devices.iter().filter(|e| kind_of(e.device_type).is_some()).map(|e| AutomationTarget { device: Some(device(e.key())).into(), ..Default::default() });
    whole.chain(each).collect()
}

/// What the devices of a target can be told; nothing for a device the house does not have.
fn whats_of(target: &AutomationTarget, devices: &[RoomEndpoint]) -> Vec<What> {
    let named = target.device.as_ref().map(|d| (d.node_id, d.endpoint));
    let kind = target.kind.enum_value().ok();
    let them: Vec<&RoomEndpoint> = devices
        .iter()
        .filter(|e| match named {
            Some(key) => e.key() == key,
            None => kind_of(e.device_type) == kind && (target.room.is_empty() || e.room.trim() == target.room),
        })
        .collect();
    let Some(first) = them.first() else { return Vec::new() };
    let on_off = [What::On(true), What::On(false)];
    match kind_of(first.device_type) {
        Some(AutomationKind::AUTOMATION_LIGHT) => {
            let dims = them.iter().any(|e| e.device_type == rooms::DIMMABLE_LIGHT);
            let levels = (1..=10).map(|v| What::LevelPercent(v * 10)).filter(|_| dims);
            on_off.into_iter().chain(levels).collect()
        }
        Some(AutomationKind::AUTOMATION_PLUG) => on_off.to_vec(),
        Some(AutomationKind::AUTOMATION_THERMOSTAT) => {
            // whole degrees every one of them takes
            let limits = them.iter().filter_map(|e| e.setpoint_limits);
            let (lo, hi) = limits.fold(HEATING_C, |(lo, hi), (l, h)| (lo.max(l), hi.min(h)));
            (lo.ceil() as i32..=hi.floor() as i32).map(|c| What::HeatingC(c as f32)).collect()
        }
        Some(AutomationKind::AUTOMATION_FAN) => {
            let has = |part: &str| them.iter().all(|e| e.fan_sequence.is_empty() || e.fan_sequence.contains(part));
            let auto = them.iter().all(|e| e.fan_sequence.contains("Auto"));
            let modes = [("Off", true), ("Low", has("Low")), ("Medium", has("Med")), ("High", has("High")), ("Auto", auto)];
            modes.into_iter().filter(|(_, on)| *on).map(|(m, _)| What::FanMode(m.to_string())).collect()
        }
        Some(AutomationKind::AUTOMATION_COVER) => {
            // a covering without a position takes the ends only
            let places = them.iter().all(|e| e.closed_percent.is_some());
            [0, 25, 50, 75, 100].into_iter().filter(|p| places || p % 100 == 0).map(What::ClosedPercent).collect()
        }
        _ => Vec::new(),
    }
}

/// Cuts `text` to at most `bytes`, between two characters.
pub fn fit(text: &mut String, bytes: usize) {
    let mut end = text.len().min(bytes);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
}

#[cfg(test)]
mod tests {
    use super::*;
    use everyware_ui_core::keyboard::{key_of_node, Key};

    fn device_of(node_id: u64, device_type: u32, name: &str) -> RoomEndpoint {
        RoomEndpoint { node_id, endpoint: 1, device_type, name: name.into(), room: "Bedroom".into(), online: true, ..Default::default() }
    }

    /// A lamp that dims, a plug, a door's sensor and a fan with two speeds.
    fn house() -> Vec<RoomEndpoint> {
        let fan = RoomEndpoint { fan_sequence: "OffLowHigh".into(), ..device_of(4, rooms::FAN, "Fan") };
        vec![device_of(1, rooms::DIMMABLE_LIGHT, "Lamp"), device_of(2, rooms::PLUG, "Coffee"), device_of(3, rooms::CONTACT_SENSOR, "Balcony"), fan]
    }

    /// A sheet at work: taps by the nodes' names, as harry reports them.
    struct Desk {
        sheet: RoutineSheet,
        keyboard: Keyboard,
        house: Vec<RoomEndpoint>,
        now: Instant,
        sent: u32,
    }

    impl Desk {
        fn new(rule: Option<&AutomationRule>) -> Self {
            let mut sheet = RoutineSheet::default();
            sheet.resize(594.0);
            let house = house();
            sheet.open(rule, &house, true);
            Desk { sheet, keyboard: Keyboard::default(), house, now: Instant::now(), sent: 0 }
        }

        /// A tap; its command goes out under the next number (the last one: `sent`).
        fn tap(&mut self, node: &str) -> Option<AutomationsCommand> {
            self.sheet.on(node, Gesture::DOWN, self.now, &mut self.keyboard, &self.house, true);
            let command = self.sheet.on(node, Gesture::UP, self.now, &mut self.keyboard, &self.house, true)?;
            self.sent += 1;
            self.sheet.sent(self.sent, true);
            Some(command)
        }

        fn choices(&self) -> Vec<&str> {
            self.sheet.choices.rows().iter().map(|r| r.title.as_str()).collect()
        }

        /// Opens a field's choices and takes the one with this text.
        fn pick(&mut self, field: Field, text: &str) {
            self.tap(field.node());
            assert_eq!(self.sheet.pages.selected, PAGE_CHOICES, "{field:?}");
            let row = self.choices().iter().position(|t| *t == text).unwrap_or_else(|| panic!("{text} not in {:?}", self.choices()));
            // a tap, whatever the list scrolled to
            self.tap(&format!("#routine/choices/{row}"));
            assert_eq!(self.sheet.pages.selected, PAGE_FORM);
        }

        fn row(&self, field: Field) -> Option<&ListItem> {
            self.sheet.fields().find(|(f, _, shown)| *f == field && *shown).map(|(_, row, _)| row)
        }

        fn shows(&self, field: Field) -> Option<&str> {
            self.row(field).map(|r| r.subtitle.as_str())
        }
    }

    fn lamp() -> AutomationTarget {
        AutomationTarget { device: Some(device((1, 1))).into(), ..Default::default() }
    }

    fn act(target: AutomationTarget, what: What) -> AutomationAction {
        AutomationAction { target: Some(target).into(), what: Some(what), ..Default::default() }
    }

    fn rule(when: When, actions: Vec<AutomationAction>) -> AutomationRule {
        AutomationRule { id: 7, name: "Night".into(), enabled: false, trigger: Some(AutomationTrigger { when: Some(when), ..Default::default() }).into(), actions, ..Default::default() }
    }

    #[test]
    fn a_new_routine_from_the_form() {
        let mut d = Desk::new(None);
        assert!(!d.sheet.is_edit() && !d.sheet.save.press.enabled);
        assert_eq!((d.shows(Field::When), d.shows(Field::Value), d.shows(Field::Sensor)), (Some("Choose"), None, None));
        assert!(!d.row(Field::Action(0)).unwrap().press.enabled, "a device first");
        d.pick(Field::When, "At a time");
        assert_eq!((d.shows(Field::Value), d.shows(Field::Sensor)), (Some("07:00"), None));
        d.pick(Field::Value, "22:30");
        assert!(!d.sheet.save.press.enabled, "it does nothing yet");
        d.pick(Field::Device(0), "Lamp");
        assert_eq!(d.sheet.rule(), None, "what the lamp is told is missing");
        assert!(d.tap("#routine/save").is_none());
        d.pick(Field::Action(0), "40 %");
        d.pick(Field::Device(1), "All plugs");
        assert!(!d.sheet.save.press.enabled, "the second one is half done");
        d.pick(Field::Action(1), "Off");
        let Some(Command::CreateRule(c)) = d.tap("#routine/save").and_then(|c| c.command) else { panic!("no command") };
        let plugs = AutomationTarget { kind: AutomationKind::AUTOMATION_PLUG.into(), ..Default::default() };
        let mut want = rule(When::AtMinute(1350), vec![act(lamp(), What::LevelPercent(40)), act(plugs, What::On(false))]);
        (want.id, want.name, want.enabled) = (0, String::new(), true);
        assert_eq!(c.rule.as_ref(), Some(&want));
        // it waits for the bundle: a second tap sends nothing, nothing else changes, the answer
        // closes it
        d.tap(Field::When.node());
        assert_eq!(d.sheet.pages.selected, PAGE_FORM);
        assert!(d.tap("#routine/save").is_none());
        d.sheet.answered(d.sent + 1, true, "");
        assert!(d.sheet.is_open(), "another command's answer");
        d.sheet.answered(d.sent, true, "");
        assert!(!d.sheet.is_open());
    }

    #[test]
    fn a_routine_goes_through_the_form_unchanged() {
        let any = |device: Option<AutomationDevice>| AutomationOpened { device: device.into(), ..Default::default() };
        let damp = AutomationThreshold { quantity: AutomationQuantity::AUTOMATION_HUMIDITY.into(), above: true, limit: 61.5, ..Default::default() };
        let whens = [
            When::AtMinute(1357),
            When::Sunset(AutomationSunset::new()),
            When::Threshold(damp),
            When::Opened(any(Some(device((9, 9))))),
            When::Presence(HousePresence::HOUSE_ASLEEP.into()),
        ];
        let more: Vec<_> = (0..4).map(|i| act(lamp(), What::LevelPercent(33 + i))).collect();
        for when in whens {
            for n in 1..=4 {
                let mut r = rule(when.clone(), more[..n].to_vec());
                r.only_dark = true;
                let mut d = Desk::new(Some(&r));
                let Some(Command::UpdateRule(c)) = d.tap("#routine/save").and_then(|c| c.command) else { panic!("no command") };
                assert_eq!(c.rule.as_ref(), Some(&r));
            }
        }
    }

    #[test]
    fn a_value_the_list_does_not_have_stays_until_another_is_chosen() {
        let mut d = Desk::new(Some(&rule(When::AtMinute(1357), vec![act(lamp(), What::LevelPercent(33))])));
        assert_eq!((d.shows(Field::Value), d.shows(Field::Action(0))), (Some("22:37"), Some("33 %")));
        d.tap(Field::Value.node());
        let at = d.sheet.choices.selected().expect("it is the chosen one");
        assert_eq!(d.choices()[at - 1..=at + 1], ["22:30", "22:37", "22:45"]);
        // in sight, not at the top of a long list
        assert!(d.sheet.choices.scroll_at(d.now) > 0.0);
        d.tap("#routine/back");
        assert_eq!((d.sheet.pages.selected, d.shows(Field::Value)), (PAGE_FORM, Some("22:37")));
        // the same kind again keeps the time, another one starts over
        d.pick(Field::When, "At a time");
        assert_eq!(d.shows(Field::Value), Some("22:37"));
        d.pick(Field::When, "Presence changes");
        assert_eq!(d.shows(Field::Value), Some("Away"));
    }

    #[test]
    fn the_choices_are_what_the_house_has_and_can_do() {
        let mut d = Desk::new(None);
        d.tap(Field::When.node());
        assert_eq!(d.choices(), ["At a time", "At sunset", "Presence changes", "A door or window opens", "A door or window opens after sunset"], "no humidity or temperature here");
        d.tap("#routine/back");
        d.tap(Field::Device(0).node());
        assert_eq!(d.choices(), ["All lights", "All plugs", "All fans", "Lamp", "Coffee", "Fan"], "a sensor does nothing");
        d.tap("#routine/back");
        d.tap(Field::Device(1).node());
        assert_eq!(d.choices()[0], "Nothing more");
        d.tap("#routine/back");
        d.pick(Field::Device(0), "Fan");
        d.tap(Field::Action(0).node());
        assert_eq!(d.choices(), ["Off", "Low", "High"]);
        d.tap("#routine/back");
        d.pick(Field::Action(0), "High");
        // another device: what it cannot do is chosen again
        d.pick(Field::Device(0), "Coffee");
        assert_eq!((d.shows(Field::Action(0)), d.sheet.save.press.enabled), (Some("Choose"), false));
        d.pick(Field::Action(0), "On");
        d.pick(Field::Device(0), "Lamp");
        assert_eq!(d.shows(Field::Action(0)), Some("On"), "a lamp can be on too");
        d.pick(Field::When, "A door or window opens after sunset");
        d.pick(Field::Sensor, "Balcony");
        let r = d.sheet.rule().unwrap();
        assert!(r.only_dark && matches!(r.trigger.when, Some(When::Opened(ref o)) if o.device.as_ref() == Some(&device((3, 1)))));
        // the second action is taken away again
        d.pick(Field::Device(1), "Lamp");
        assert!(d.sheet.rule().is_none());
        d.pick(Field::Device(1), "Nothing more");
        assert_eq!(d.sheet.rule().unwrap().actions.len(), 1);
    }

    #[test]
    fn limits_of_the_devices_bound_the_choices() {
        let warm = |id, limits| RoomEndpoint { setpoint_limits: limits, local_c: Some(20.0), ..device_of(id, rooms::THERMOSTAT, "") };
        let all = AutomationTarget { kind: AutomationKind::AUTOMATION_THERMOSTAT.into(), ..Default::default() };
        let degrees = |house: &[RoomEndpoint]| whats_of(&all, house).iter().map(what_text).collect::<Vec<_>>();
        assert_eq!(degrees(&[warm(1, Some((16.5, 25.0))), warm(2, Some((7.0, 19.0)))]), ["17°", "18°", "19°"]);
        assert_eq!(degrees(&[warm(1, None)]).len(), 31);
        let blinds = |closed| vec![RoomEndpoint { closed_percent: closed, ..device_of(5, rooms::WINDOW_COVERING, "") }];
        let cover = AutomationTarget { kind: AutomationKind::AUTOMATION_COVER.into(), ..Default::default() };
        assert_eq!(whats_of(&cover, &blinds(None)).len(), 2, "open and closed only");
        assert_eq!(whats_of(&cover, &blinds(Some(0.0))).len(), 5);
        assert!(whats_of(&lamp(), &[]).is_empty());
        assert!(triggers(&[warm(1, None)]).iter().any(|(w, _)| when_kind(w, false) == "Temperature under"));
    }

    #[test]
    fn a_name_is_typed_and_no_longer_than_it_may_be() {
        let mut d = Desk::new(Some(&rule(When::AtMinute(1), vec![act(lamp(), What::On(true))])));
        d.sheet.form.field_mut(0).text = "ü".repeat(16);
        d.tap("#routine/name");
        assert!(d.sheet.form.focused().is_some());
        let letter = Keyboard::key_nodes().into_iter().find(|n| matches!(key_of_node(n), Some(Key::Char(..)))).unwrap();
        d.tap(&letter);
        assert_eq!(d.sheet.form.field(0).text, "ü".repeat(16), "32 bytes are full");
        // beside the card: the keyboard goes first
        d.tap("#routine/scrim");
        assert!(d.sheet.is_open() && d.sheet.form.focused().is_none());
        d.sheet.form.field_mut(0).text = "  Bed time ".into();
        assert_eq!(d.sheet.rule().unwrap().name, "Bed time");
        d.tap("#routine/scrim");
        assert!(!d.sheet.is_open());
    }

    #[test]
    fn delete_asks_once_and_only_for_a_routine_of_the_house() {
        let mut d = Desk::new(None);
        assert!(d.tap("#routine/delete").is_none() && d.tap("#routine/delete").is_none());
        let mut d = Desk::new(Some(&rule(When::AtMinute(1), vec![act(lamp(), What::On(true))])));
        assert!(d.tap("#routine/delete").is_none());
        assert_eq!(d.sheet.delete.label, "Really delete?");
        // anything else takes it back
        d.tap("#routine/name");
        d.sheet.follow(None, &d.house, true, d.now);
        assert_eq!(d.sheet.delete.label, "Delete");
        assert!(d.tap("#routine/delete").is_none());
        let c = d.tap("#routine/delete").expect("the second tap deletes");
        assert!(matches!(c.command, Some(Command::DeleteRule(ref r)) if r.id == 7));
        d.sheet.answered(d.sent, true, "");
        assert!(!d.sheet.is_open());
    }

    #[test]
    fn a_refusal_stays_in_the_sheet_with_its_reason() {
        let r = rule(When::AtMinute(1), vec![act(lamp(), What::On(true))]);
        let mut d = Desk::new(Some(&r));
        d.tap("#routine/save").unwrap();
        assert!(!d.sheet.save.press.enabled);
        d.sheet.answered(d.sent, false, "no such routine");
        assert!(d.sheet.is_open() && d.sheet.save.press.enabled);
        assert_eq!(d.sheet.message, "No such routine");
        // the link is down
        d.tap("#routine/save").unwrap();
        assert_eq!(d.sheet.message, "");
        d.sheet.sent(9, false);
        assert_eq!((d.sheet.message.as_str(), d.sheet.save.press.enabled), ("The house is not connected", true));
        // no answer
        d.tap("#routine/save").unwrap();
        d.sheet.follow(None, &d.house, true, d.now + rooms::PENDING);
        assert_eq!(d.sheet.message, "The house did not answer");
        // cancelled, and the same command from the sheet that opened next: the late answer to the
        // first one is not the second one's
        d.tap("#routine/save").unwrap();
        let late = d.sent;
        d.tap("#routine/cancel");
        d.sheet.open(Some(&r), &d.house, true);
        d.sheet.answered(late, true, "");
        assert!(d.sheet.is_open());
        d.tap("#routine/save").unwrap();
        d.sheet.answered(late, false, "no such routine");
        assert_eq!((d.sheet.message.as_str(), d.sheet.save.label.as_str()), ("", "Saving…"));
        d.sheet.answered(d.sent, true, "");
        assert!(!d.sheet.is_open());
    }

    #[test]
    fn the_switch_of_the_routine_is_the_bundles_when_it_is_saved() {
        let r = rule(When::AtMinute(1), vec![act(lamp(), What::On(true))]);
        let mut d = Desk::new(Some(&r));
        let on = AutomationRule { enabled: true, ..r.clone() };
        d.sheet.follow(Some(&on), &d.house, true, d.now);
        assert_eq!(d.sheet.rule(), Some(on));
    }
}
