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

// activity-patch.js: the sheet of the activity log ("View all" on the Automations screen), an
// instance of the library's #sheet as a dialog with its own content component, at the kiwi level.
// Run after routine-patch.js (build.sh), so its layer is above the other sheets.
//
// Adds:
// - #activity-content in the Library: the title, #activity/close (a tonal icon button), the list
//   #activity/list (#list-item kind text, one line, wide: the event, its time at the end) and
//   #activity/scrollbar. The list ends in half a row: it goes on below. Without an event the app
//   shows one row that says so.
// - #activity over #smarthome-root: #sheet layout=dialog, state=closed, in a plain absolute frame,
//   its content swapped for #activity-content and its parts named #activity/scrim, /card, /content.
//
// Node names are the contract with the smarthome app (activity.rs, ui_model.rs): change both.

let { key, authoring, C, FONT } = {};

const ROOT = '#smarthome-root';
const SCREEN_W = 1920, SCREEN_H = 1080;
// the dialog's content area (components-patch.js: 1120, 40 inside)
const CONTENT_W = 1120 - 80;
const PITCH = 80, LIST_Y = 64, LIST_H = 8.5 * PITCH;
// the preview
const EVENTS = [
  ['Evening in Bedroom ran', '19:04'], ['Sunset ran', '18:12'], ['Set to At home', '17:46'], ['Leaving home ran', '08:20'], ['Set to Away', '08:20'],
  ['Good morning: Living blinds offline', '07:00'], ['Good night ran', 'NOV 9 · 23:10'], ['Humidity over 60 % ran', 'NOV 9 · 21:35'], ['Reading in Living room ran', 'NOV 9 · 20:02'],
];

module.exports = function patch(msg, helpers) {
  ({ key, authoring, C, FONT } = helpers);
  const A = authoring(msg, 'activity');
  const { nodes, kids, log, frame } = A;
  if (nodes.some(n => /^#activity(\/|-content|$)/.test(n.name || ''))) throw new Error('#activity already present');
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
  const row = variant('#list-item', 'state=default, kind=text, lines=one, size=wide');
  const close = variant('#icon-button', 'kind=tonal, state=default, icon=x, size=regular');

  const y0 = lib.size.y + 80;
  const CONTENT_H = LIST_Y + LIST_H;
  const content = A.componentSet(lib, '#activity-content', 80, y0, [['state', ['default']]], CONTENT_W, CONTENT_H, 0, 0, (s) => {
    const box = A.hugBox(s, CONTENT_W, CONTENT_H);
    A.text(box, 'Title', 0, 0, 600, 40, 'Activity', 28, FONT.semibold, C.ink, 'LEFT', 'CENTER');
    // the button's right edge over the scrollbar's, its middle on the title's
    const slot = frame(box, '#activity/close', CONTENT_W - close.size.x, (40 - close.size.y) / 2, close.size.x, close.size.y);
    A.instance(slot, '#activity/close/preview', 0, 0, close);
    const list = frame(box, '#activity/list', 0, LIST_Y, row.size.x, LIST_H, { frameMaskDisabled: false });
    EVENTS.forEach(([what, when], i) => A.instance(list, `#activity/list/preview-${i + 1}`, 0, i * PITCH, row, undefined,
      [labelled(row, '#list-item/title', what), labelled(row, '#list-item/trailing-text', when)]));
    A.scrollbarSlot(box, '#activity/scrollbar', row.size.x + 16, LIST_Y, LIST_H);
  }, { rows: true });
  lib.size = { x: lib.size.x, y: y0 + content.set.size.y + 80 };

  const layer = frame(root, 'Activity layer', 0, 0, SCREEN_W, SCREEN_H, { stackPositioning: 'ABSOLUTE' });
  A.sheetInstance(layer, '#activity', 0, 0, variant('#sheet', 'layout=dialog, state=closed'), content.symbols['state=default']);

  log(`added ${A.count()} nodes: #activity-content in the Library, #activity (#sheet dialog, closed, content swapped) over ${ROOT}`);
  return msg;
};
