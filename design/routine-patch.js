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

// routine-patch.js: the sheet of a routine (the Automations screen's "+ Add" and a tap on a
// routine's row), an instance of the library's #sheet as a dialog with its own content component,
// at the kiwi level. Run after event-patch.js (build.sh), so its layer is above the other sheets.
//
// Adds:
// - #routine-content in the Library: two pages side by side in a frame that clips them (the app
//   slides them, ui-lib screens.rs Pages, as the settings'):
//   - #routine/page-form: #routine/title, then the fields, each a row of the library's
//     #list-item (kind chevron, the label over what is chosen) in a slot, two in a line:
//       #routine/when      #routine/value     what starts it; its time, limit or presence
//       #routine/sensor                       which sensor
//       #routine/device-1  #routine/action-1  what it does
//       #routine/device-2  #routine/action-2  a second one, optional
//     #routine/name (the library's #input-field), #routine/delete (a ghost button in the error
//     tone), #routine/message (why the house refused it), #routine/cancel and #routine/save.
//     The app hides what a trigger does not have, and Delete for a new routine.
//   - #routine/page-choices: #routine/back, #routine/choices-title, the list #routine/choices
//     (#list-item plain, one line, wide) and #routine/choices-scrollbar.
//   With the screen's keyboard open the card goes to the top (ui-lib sheet.rs): the name's field
//   is above the keys, so nothing of the form but its buttons is under them.
// - #routine over #smarthome-root: #sheet layout=dialog, state=closed, in a plain absolute frame,
//   its content swapped for #routine-content and its parts named #routine/scrim, /card, /content.
//
// Node names are the contract with the smarthome app (routine.rs, ui_model.rs): change both.

let { key, authoring, C, FONT } = {};

const ROOT = '#smarthome-root';
const SCREEN_W = 1920, SCREEN_H = 1080;
// the dialog's content area (components-patch.js: 1120, 40 inside)
const CONTENT_W = 1120 - 80;
const PITCH = 80;
// the preview: a routine with everything set
const FORM = [
  ['#routine/when', 'When', 'Humidity over'], ['#routine/value', 'Limit', '60 %'],
  ['#routine/sensor', 'Sensor', 'Bathroom humidity'], null,
  ['#routine/device-1', 'Do', 'Office fan'], ['#routine/action-1', 'What', 'High'],
  ['#routine/device-2', 'And', 'Nothing more'], ['#routine/action-2', 'What', 'Choose'],
];
const CHOICES = ['At a time', 'At sunset', 'Presence changes', 'A door or window opens', 'A door or window opens after sunset', 'Humidity over', 'Humidity under'];

module.exports = function patch(msg, helpers) {
  ({ key, authoring, C, FONT } = helpers);
  const A = authoring(msg, 'routine');
  const { nodes, kids, log, frame } = A;
  if (nodes.some(n => /^#routine(\/|-content|$)/.test(n.name || ''))) throw new Error('#routine already present');
  const page1 = nodes.find(n => n.type === 'CANVAS' && n.name === 'Page 1');
  const root = kids(key(page1.guid)).find(n => n.name === ROOT);
  if (!root) throw new Error(ROOT + ' not found on Page 1');
  const lib = nodes.find(n => n.name === 'Library' && n.type === 'FRAME');
  if (!lib) throw new Error('Library missing: run components-patch.js first');
  const variant = (set, name) => {
    const s = nodes.find(n => n.isStateGroup && n.name === set);
    const v = s && kids(key(s.guid)).find(n => n.name === name);
    if (!v) throw new Error(`${set} ${name} missing: run components-patch.js first`);
    return v;
  };
  const labelled = (v, layer, text) => {
    const l = A.under(v, layer);
    return { guidPath: { guids: [l.guid] }, textData: { characters: text, lines: l.textData.lines } };
  };
  const slot = (parent, name, x, y, v, overrides = []) => {
    const f = frame(parent, name, x, y, v.size.x, v.size.y);
    A.instance(f, name + '/preview', 0, 0, v, undefined, overrides);
    return f;
  };
  const field = variant('#list-item', 'state=default, kind=chevron, lines=two, size=column');
  const choice = state => variant('#list-item', `state=${state}, kind=plain, lines=one, size=wide`);
  const input = variant('#input-field', 'state=default');
  const button = kind => variant('#button', `kind=${kind}, state=default, size=regular`);
  const back = variant('#button', 'kind=ghost, state=default, size=compact');

  // the form's lines: the title, the trigger (two lines), a gap, the actions (two lines), the
  // name, the buttons
  const RIGHT_X = CONTENT_W - field.size.x;
  const TRIGGER_Y = 64, ACTIONS_Y = TRIGGER_Y + 2 * PITCH + 16, NAME_Y = ACTIONS_Y + 2 * PITCH + 16;
  const BUTTONS_Y = NAME_Y + input.size.y + 16, CONTENT_H = BUTTONS_Y + button('primary').size.y;
  const CHOICES_Y = 64, CHOICES_H = CONTENT_H - CHOICES_Y;

  const y0 = lib.size.y + 80;
  const content = A.componentSet(lib, '#routine-content', 80, y0, [['state', ['default']]], CONTENT_W, CONTENT_H, 0, 0, (s) => {
    const box = A.hugBox(s, CONTENT_W, CONTENT_H);
    // Both pages at full opacity: harry takes no taps on what the design draws transparent; the
    // second waits out of view to the right. The frame starts 16 above for Back's height.
    const pages = frame(box, 'Pages', 0, -16, CONTENT_W, CONTENT_H + 16, { frameMaskDisabled: false });
    {
      const page = frame(pages, '#routine/page-form', 0, 16, CONTENT_W, CONTENT_H);
      A.text(page, '#routine/title', 0, 0, CONTENT_W, 40, 'New routine', 28, FONT.semibold, C.ink, 'LEFT', 'CENTER');
      FORM.forEach((f, i) => {
        if (!f) return;
        const line = Math.floor(i / 2), y = line < 2 ? TRIGGER_Y + line * PITCH : ACTIONS_Y + (line - 2) * PITCH;
        slot(page, f[0], i % 2 ? RIGHT_X : 0, y, field, [labelled(field, '#list-item/title', f[1]), labelled(field, '#list-item/subtitle', f[2])]);
      });
      slot(page, '#routine/name', 0, NAME_Y, input, [labelled(input, '#input-field/placeholder', 'Name'), labelled(input, '#input-field/helper', 'Without a name it goes by its trigger')]);
      const [cancel, save, del] = [button('secondary'), button('primary'), button('ghost-error')];
      const SAVE_X = CONTENT_W - save.size.x, CANCEL_X = SAVE_X - 16 - cancel.size.x;
      slot(page, '#routine/delete', 0, BUTTONS_Y, del, [labelled(del, '#button/label', 'Delete')]);
      // two lines beside the buttons: the house's reason, or what the form cannot show
      const MSG_X = del.size.x + 16;
      A.text(page, '#routine/message', MSG_X, BUTTONS_Y, CANCEL_X - 16 - MSG_X, button('primary').size.y, 'The house did not answer', 16, FONT.regular, C.ink2, 'LEFT', 'CENTER', { maxLines: 2, textTruncation: 'ENDING' });
      slot(page, '#routine/cancel', CANCEL_X, BUTTONS_Y, cancel, [labelled(cancel, '#button/label', 'Cancel')]);
      slot(page, '#routine/save', SAVE_X, BUTTONS_Y, save, [labelled(save, '#button/label', 'Save')]);
    }
    {
      const page = frame(pages, '#routine/page-choices', CONTENT_W, 16, CONTENT_W, CONTENT_H);
      slot(page, '#routine/back', 0, -8, back, [labelled(back, '#button/label', '‹ Back')]);
      A.text(page, '#routine/choices-title', back.size.x + 8, 0, CONTENT_W - back.size.x - 8, 40, 'When', 28, FONT.semibold, C.ink, 'LEFT', 'CENTER');
      const list = frame(page, '#routine/choices', 0, CHOICES_Y, choice('default').size.x, CHOICES_H, { frameMaskDisabled: false });
      CHOICES.forEach((text, i) => {
        const r = choice(i === 5 ? 'selected' : 'default');
        A.instance(list, `#routine/choices/preview-${i + 1}`, 0, i * PITCH, r, undefined, [labelled(r, '#list-item/title', text)]);
      });
      A.scrollbarSlot(page, '#routine/choices-scrollbar', choice('default').size.x + 16, CHOICES_Y, CHOICES_H);
    }
  }, { rows: true });
  lib.size = { x: lib.size.x, y: y0 + content.set.size.y + 80 };

  const layer = frame(root, 'Routine layer', 0, 0, SCREEN_W, SCREEN_H, { stackPositioning: 'ABSOLUTE' });
  A.sheetInstance(layer, '#routine', 0, 0, variant('#sheet', 'layout=dialog, state=closed'), content.symbols['state=default']);

  log(`added ${A.count()} nodes: #routine-content in the Library, #routine (#sheet dialog, closed, content swapped) over ${ROOT}`);
  return msg;
};
