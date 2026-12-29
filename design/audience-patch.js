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

// audience-patch.js: the Audience tab, a talk's phones as lights in the night, at the kiwi level.
// Run after camera-patch.js (build.sh): the header and the bottom bar must have all they get, as
// their light copies are made here.
//
// Two component sets, state=hidden (empty: a house without an audience carries none of this) and
// state=shown, each with an instance on the dashboard in a plain absolute frame:
// - #audience-sky (instance #audience/night-sky, under everything of the dashboard): the whole
//   screen's sky from audience-pictures.js, and the header and the bottom bar in light ink on
//   faint glass (#audience/header, #audience/bar). They are copies of the dashboard's own, so they
//   differ in the colours only; their slots have names of their own (SLOTS). The app fades the
//   dashboard's header and bar out where these come in.
// - #audience-screen (instance #audience, at the screens' place): on the left the logo, the count,
//   the connection and the two scenes, on the right 200 seats, each a small point that stays and
//   the light over it (#audience/light-<i>: a cool one, and over all of them the warm ones in #audience/warm).
//
// The Library's #tabs, #dropdown and #button are drawn for a light screen: what the light copies
// and the two scenes need of them is here in light ink, as sets of this app with the Library's
// variant and part names (NIGHT), so the same component drives both. Its icon buttons have a kind
// for a dark ground (scrim).
//
// Node names are the contract with the smarthome app: change both.

const path = require('path');
let { key, authoring, C, FONT } = {};

const ROOT = '#smarthome-root';
const SCREEN_W = 1920, SCREEN_H = 1080;
const { CONTENT } = require(path.join(__dirname, 'screens-patch.js'));

// 200 seats, 20 a row, 60 apart, below the header's open presence list (it ends 124 into the
// content). A light is wider than its seat: its shine
const SEATS = 200, SEAT_COLS = 20, SEAT_PITCH = 60, SEAT = 56, SEAT_FREE = 5;
const SEATS_W = (SEAT_COLS - 1) * SEAT_PITCH + SEAT, SEATS_X = CONTENT.w - SEATS_W, SEATS_Y = 124;
const HALL_W = 600, LOGO = 440, LOGO_X = (HALL_W - LOGO) / 2, LOGO_Y = 0;
// the sky: where the light of a morning begins and where the land does; no star behind the
// header's texts, the logo and the count, nor behind the seats, where it would look like a phone
const SKY_LOW = 700, SKY_HORIZON = 890;
const KEPT = [[40, 36, 400, 108], [641, 44, 1279, 100], [1551, 44, 1872, 100], [CONTENT.x + 40, 128, CONTENT.x + 560, 780], [CONTENT.x + SEATS_X, CONTENT.y + SEATS_Y, SCREEN_W, SKY_HORIZON]];
// the preview: 87 phones
const PHONES = 87;

// the slots of the light copies, by the dashboard's
const SLOTS = {
  '#home/tabs': '#audience/tabs', '#status/presence': '#audience/presence', '#status/game': '#audience/game', '#status/wifi': '#audience/wifi',
  '#intercom/talk': '#audience/talk', '#door/details': '#audience/door', '#settings': '#audience/settings',
};
// the Library's sets in light ink
const NIGHT = { '#tabs': '#audience-tabs', '#dropdown': '#audience-dropdown', '#button': '#audience-button' };

const rgbOf = h => [1, 3, 5].map(i => parseInt(h.slice(i, i + 2), 16) / 255);
const hexOf = c => '#' + [c.r, c.g, c.b].map(v => Math.round(v * 255).toString(16).padStart(2, '0')).join('');
// the ink of the light screen -> the ink of the sky
const INK = { '#24364c': '#ffffff', '#6c7e93': '#bac7eb', '#4268b2': '#a9c8ff', '#a3b1c2': '#7f8db8', '#bdcdde': '#5b6a99' };
// the open list of the presence: a sheet of the night
const LIST = '#1a2550';

module.exports = function patch(msg, helpers) {
  ({ key, authoring, C, FONT } = helpers);
  const A = authoring(msg, 'audience');
  const { nodes, kids, log, frame, rect } = A;
  if (nodes.some(n => /^#audience/.test(n.name || ''))) throw new Error('#audience already present');
  const byName = (name, of = nodes) => {
    const n = of.find(x => x.name === name);
    if (!n) throw new Error(`${name} not found`);
    return n;
  };
  const inOrder = n => kids(key(n.guid)).slice().sort((a, b) => (a.parentIndex.position < b.parentIndex.position ? -1 : 1));
  const inside = n => inOrder(n).flatMap(c => [c, ...inside(c)]);
  const page1 = nodes.find(n => n.type === 'CANVAS' && n.name === 'Page 1');
  const root = byName(ROOT, kids(key(page1.guid)));
  const lib = nodes.find(n => n.name === 'Library' && n.type === 'FRAME');
  const setOf = name => nodes.find(n => n.isStateGroup && n.name === name);
  const variantOf = (set, name) => byName(name, kids(key(setOf(set).guid)));
  const words = (variant, name, characters) => {
    const n = byName(name, inside(variant));
    return { guidPath: { guids: [n.guid] }, textData: { characters, lines: n.textData.lines } };
  };
  // the deep copy of a node (structuredClone keeps the texts' typed arrays), in light ink
  const lightCopy = (src, parent, x, y) => {
    const dup = structuredClone(src);
    for (const f of ['guid', 'parentIndex', 'phase', 'transform', 'size', 'type', 'name', 'prototypeInteractions']) delete dup[f];
    for (const paints of ['fillPaints', 'strokePaints']) {
      if (dup[paints]) dup[paints] = dup[paints].map(p => (p.color && INK[hexOf(p.color)] ? { ...A.solid(rgbOf(INK[hexOf(p.color)])), opacity: p.opacity } : p));
    }
    const n = A.base(parent, src.type, src.name, x, y, src.size.x, src.size.y, dup);
    for (const c of inOrder(src)) if (src.type !== 'INSTANCE') lightCopy(c, n, c.transform.m02, c.transform.m12);
    return n;
  };
  const drop = n => { inside(n).concat(n).forEach(x => nodes.splice(nodes.indexOf(x), 1)); };
  // A surface the app shows by its opacity (0 to 1) and that is faint all the same: a frame of
  // its name with the faint surface in it
  const faint = (n, rgb, opacity) => {
    const { m02: x, m12: y } = n.transform, r = n.cornerRadius;
    Object.assign(n, { type: 'FRAME', fillPaints: [], strokePaints: [], effects: [], cornerRadius: 0, frameMaskDisabled: true, opacity: n.opacity > 0 ? 1 : 0 });
    rect(n, 'surface', 0, 0, n.size.x, n.size.y, rgb, r, { opacity });
    n.transform = { ...n.transform, m02: x, m12: y };
  };

  // ---- 1. the components in light ink
  let y = lib.size.y + 80;
  const nightSet = (from, props, w, h, edit) => {
    const set = A.componentSet(lib, NIGHT[from], 80, y, props, w, h, 24, 24, (s, v) => {
      const src = variantOf(from, props.map(([p]) => `${p}=${v[p]}`).join(', '));
      inOrder(src).forEach(c => lightCopy(c, s, c.transform.m02, c.transform.m12));
      edit(s, name => byName(name, inside(s)));
    });
    y += set.set.size.y + 80;
    return set.symbols;
  };
  const sizeOf = (set, variant) => { const { x, y: h } = variantOf(set, variant).size; return [x, h]; };
  const STATES = ['default', 'disabled'];
  const TAB = 'tabs=4, state=default', PRESENCE = 'state=default', SCENE = 'kind=secondary, state=default, size=regular';
  const tabs = nightSet('#tabs', [['tabs', ['4']], ['state', STATES]], ...sizeOf('#tabs', TAB), (s, part) => {
    part('bg').opacity = 0.08;
    for (let i = 1; i <= 4; i++) {
      faint(part(`#tabs/tab-${i}/selected`), C.white, 0.2);
      part(`#tabs/tab-${i}/label-selected`).fillPaints = [A.solid(C.white)];
    }
  });
  const presence = nightSet('#dropdown', [['state', STATES]], ...sizeOf('#dropdown', PRESENCE), (s, part) => {
    Object.assign(part('field'), { opacity: 0.12 });
    byName('bg', inside(part('#dropdown/list'))).fillPaints = [A.solid(rgbOf(LIST))];
    for (let i = 1; i <= 3; i++) faint(part(`#dropdown/item/${i}/selected`), C.white, 0.16);
  });
  const scenes = nightSet('#button', [['kind', ['secondary']], ['state', STATES], ['size', ['regular']]], ...sizeOf('#button', SCENE), (s, part) => {
    faint(part('#button/pressed'), C.white, 0.22);
    const [w, h] = [s.size.x, s.size.y], first = inOrder(s)[0].parentIndex.position;
    const bg = rect(s, 'bg', 0, 0, w, h, C.white, h / 2, { opacity: 0.14 }), line = rect(s, 'line', 0, 0, w, h, null, h / 2, { ...A.stroke(C.white, 1.5), opacity: 0.45 });
    [bg, line].forEach((n, i) => { n.parentIndex.position = String.fromCharCode(first.charCodeAt(0) - 1) + '!"'[i]; });
  });

  // a slot: a frame named for the app with a preview instance of a component
  const preview = (slot, variant, overrides) => A.instance(slot, slot.name + '/preview', 0, 0, variant, undefined, overrides);
  const slotted = (parent, name, x, y, variant, overrides) => {
    const slot = frame(parent, name, x, y, variant.size.x, variant.size.y);
    preview(slot, variant, overrides);
    return slot;
  };

  // ---- 2. the sky with the light copies of the header and the bottom bar
  const pictures = require(path.join(__dirname, 'audience-pictures.js'))(A, msg, helpers.pathBlob, key);
  const header = byName('Home status', kids(key(root.guid))), bar = byName('Communication and access', kids(key(root.guid)));
  const icon = (kind, name, size) => variantOf('#icon-button', `kind=${kind}, state=default, icon=${name}, size=${size}`);
  const TABS = ['Overview', 'Rooms', 'Automations', 'Audience'];
  const chosen = [...TABS.map((label, i) => [i + 1, label])].flatMap(([i, label]) => [
    words(tabs[TAB], `#tabs/tab-${i}/label`, label), words(tabs[TAB], `#tabs/tab-${i}/label-selected`, label),
    ...[['selected', i === 4], ['label', i !== 4], ['label-selected', i === 4]].map(([part, on]) => ({ guidPath: { guids: [byName(`#tabs/tab-${i}/${part}`, inside(tabs[TAB])).guid] }, opacity: on ? 1 : 0 })),
  ]);
  const inTheNight = {
    '#home/tabs': slot => {
      // the bar for four is wider than its slot and lies over the slot's middle, as the app puts it
      Object.assign(slot, { stackMode: 'NONE' });
      preview(slot, tabs[TAB], chosen).transform.m02 = (slot.size.x - tabs[TAB].size.x) / 2;
    },
    '#status/presence': slot => preview(slot, presence[PRESENCE], [words(presence[PRESENCE], '#dropdown/value', 'At home'), { guidPath: { guids: [byName('#dropdown/list', inside(presence[PRESENCE])).guid] }, opacity: 0 }]),
    '#status/game': slot => preview(slot, icon('scrim', 'gamepad', 'compact')),
    '#status/wifi': slot => preview(slot, icon('scrim', 'wifi', 'compact')),
    '#door/details': slot => preview(slot, icon('scrim', 'chevron-right', 'regular')),
    '#settings': slot => preview(slot, icon('scrim', 'settings-2', 'regular')),
  };
  // what of the header or the bar is where, in the order an auto layout puts it: the light copy must
  // have it as the dashboard has it, or its parts would jump when the tab changes
  const placesOf = top => JSON.stringify(inside(top).filter(n => !n.name.endsWith('/preview')).map(n => {
    const own = Object.keys(SLOTS).find(from => SLOTS[from] === n.name) || n.name;
    return [own, n.type, n.transform, n.size, own === '#home/tabs' ? null : [n.stackMode, n.stackSpacing, n.stackPositioning]];
  }));
  const inLight = (src, name, sky) => {
    const n = lightCopy(src, sky, src.transform.m02, src.transform.m12);
    Object.assign(n, { name, stackPositioning: undefined });
    for (const slot of inside(n).filter(x => x.name in SLOTS)) {
      const [from, was] = [slot.name, inOrder(slot)];
      slot.name = SLOTS[from];
      if (!inTheNight[from]) { was.forEach(w => { w.name = slot.name + '/preview'; }); continue; }
      was.forEach(drop);
      inTheNight[from](slot);
    }
    if (placesOf(n) !== placesOf(src)) throw new Error(`${name}: its parts are not where ${src.name} has them`);
    return n;
  };
  const skySet = A.componentSet(lib, '#audience-sky', 80, y, [['state', ['hidden', 'shown']]], SCREEN_W, SCREEN_H, 0, 48, (s, v) => {
    if (v.state === 'hidden') return;
    const c = frame(s, '#audience/sky', 0, 0, SCREEN_W, SCREEN_H, { frameMaskDisabled: false });
    pictures.sky(c, { w: SCREEN_W, h: SCREEN_H, low: SKY_LOW, horizon: SKY_HORIZON, kept: KEPT });
    const head = inLight(header, '#audience/header', c);
    byName('Home symbol', inside(head)).fillPaints = [{ ...A.solid(C.white), opacity: 0.12 }];
    const low = inLight(bar, '#audience/bar', c);
    low.fillPaints = [{ ...A.solid(C.white), opacity: 0.07 }];
    low.strokePaints = [{ ...A.solid(C.white), opacity: 0.16 }];
  }, { rows: true });
  y += skySet.set.size.y + 80;

  // ---- 3. the screen
  const audienceSet = A.componentSet(lib, '#audience-screen', 80, y, [['state', ['hidden', 'shown']]], CONTENT.w, CONTENT.h, 0, 48, (s, v) => {
    if (v.state === 'hidden') return;
    const c = frame(s, '#audience/content', 0, 0, CONTENT.w, CONTENT.h);
    // The seats a row, a frame a row: when a phone joins, harry draws its row again and keeps the
    // others. The warm light lies over the cool one in a frame of its own, so a dawn changes one
    // opacity and the cool light stays. The two of a seat have one name: they come and go together.
    const rows = (parent, seat) => {
      for (let row = 0; row < SEATS / SEAT_COLS; row++) {
        const line = frame(parent, `Row ${row + 1}`, 0, row * SEAT_PITCH, SEATS_W, SEAT);
        for (let i = 0; i < SEAT_COLS; i++) seat(line, i * SEAT_PITCH, row * SEAT_COLS + i);
      }
    };
    const hall = (parent, name, x, y, extra) => frame(parent, name, x, y, SEATS_W, (SEATS / SEAT_COLS - 1) * SEAT_PITCH + SEAT, extra);
    const light = kind => (line, x, i) => A.ellipse(line, `#audience/light-${i + 1}`, x, 0, SEAT, SEAT, null, { fillPaints: [pictures.shine(kind)], opacity: i < PHONES ? 1 : 0 });
    const night = hall(c, 'Night lights', SEATS_X, SEATS_Y), inset = (SEAT - SEAT_FREE) / 2;
    rows(hall(night, 'Free seats', 0, 0), (line, x) => rect(line, 'Free seat', x + inset, inset, SEAT_FREE, SEAT_FREE, C.white, SEAT_FREE / 2, { opacity: 0.3 }));
    rows(hall(night, 'Cool lights', 0, 0), light('cool'));
    rows(hall(c, '#audience/warm', SEATS_X, SEATS_Y, { opacity: 0 }), light('warm'));
    pictures.logo(c, LOGO_X, LOGO_Y, LOGO);
    const line = (name, dy, h, s2, size, font, rgb) => A.text(c, name, 0, LOGO_Y + LOGO + dy, HALL_W, h, s2, size, font, rgb, 'CENTER', 'TOP', { maxLines: 1, textTruncation: 'ENDING' });
    line('#audience/count', 12, 60, `${PHONES} lights online`, 44, FONT.semibold, C.white);
    line('#audience/status', 76, 28, 'Connected · night on every phone', 20, FONT.regular, rgbOf(INK['#6c7e93']));
    const scene = scenes[SCENE];
    [['#audience/morning', 'Good morning'], ['#audience/night', 'Good night']].forEach(([name, label], i) =>
      slotted(c, name, HALL_W / 2 + (i ? 8 : -8 - scene.size.x), LOGO_Y + LOGO + 128, scene, [words(scene, '#button/label', label)]));
  }, { rows: true });
  y += audienceSet.set.size.y + 80;
  lib.size = { x: lib.size.x, y };

  // ---- 4. on the dashboard, hidden: the sky under everything of it, the screen over the others
  [['Audience sky layer', '#audience/night-sky', skySet, '!', 0, 0], ['Audience layer', '#audience', audienceSet, '&', CONTENT.x, CONTENT.y]].forEach(([layerName, name, set, pos, x, top]) => {
    const layer = frame(root, layerName, 0, 0, SCREEN_W, SCREEN_H, { stackPositioning: 'ABSOLUTE' });
    layer.parentIndex.position = pos;
    A.instance(layer, name, x, top, set.symbols['state=hidden']);
  });

  // the screen has a stroke of 1 without a paint: nothing is drawn, but harry cuts what is in the
  // frame off that far from its edge, and the light page would shine around the sky
  if ((root.strokePaints || []).length) throw new Error(`${ROOT} has a border: the sky would not reach the edge`);
  root.strokeWeight = 0;

  log(`added ${A.count()} nodes: ${Object.values(NIGHT).join(', ')}, #audience-sky and #audience-screen (hidden, shown) in the Library, their instances on the dashboard`);
  return msg;
};
