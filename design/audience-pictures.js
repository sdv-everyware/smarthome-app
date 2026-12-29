// audience-pictures.js: the pictures of the Audience tab, drawn by audience-patch.js: the sky
// behind the whole screen (sky) and the project's logo with its ring (logo). They are the talk's
// page for the phones on a panel: the same shapes, colours and moments.
//
// The app moves them by opacity and position only (src/dawn.rs), so nothing here is laid out
// again: a look that comes is its own layer over the one before. What the app sets:
//   #audience/dark, -stars, -dawn, -day, -glow, -land, -land-dawn, -land-day   the sky, night at
//                           the bottom
//   #audience/ring          the ring, over the drops of light that came together in its place
//   #audience/node-<i>      the three lights of the logo, over their dark places
//   #audience/eyes-<i>      the eyes from shut (1) to open, one at a time
//   #audience/z-<i>         the cat's sleep
//   #audience/point-<i>     a point of light, drawn where it ends, on the ring; the lights of the
//                           logo and the cat are over it
//   #audience/drop-<i>      the ring's colour over it

const POINTS = 48, EYES = 6, SUN = 1900;
// harry keeps what does not change for some frames as a texture, but makes none wider than 4096: a
// frame this wide is always drawn from its shapes
const WIDE = 4400;
// the logo's own units: its picture is 413 wide and high from (20, 34.5)
const BOX = 413, LEFT = 20, TOP = 34.5;
const CENTRE = [225.4, 240.6], RADIUS = 157.5;

const rgba = h => ({ r: parseInt(h.slice(1, 3), 16) / 255, g: parseInt(h.slice(3, 5), 16) / 255, b: parseInt(h.slice(5, 7), 16) / 255, a: h.length > 7 ? parseInt(h.slice(7, 9), 16) / 255 : 1 });
const stops = list => list.map(([position, h]) => ({ position, color: rgba(h) }));

// a gradient's paint: from h0 to h1 in the node's unit square, h2 the end of its other axis
function gradient(type, [h0, h1, h2], list) {
  const b = 2 * (h2[0] - h0[0]), d = 2 * (h2[1] - h0[1]);
  const m = { a: h1[0] - h0[0], b, c: h0[0] - 0.5 * b, d: h1[1] - h0[1], e: d, f: h0[1] - 0.5 * d };
  const det = m.a * m.e - m.b * m.d;
  return { type, opacity: 1, visible: true, blendMode: 'NORMAL', stops: stops(list),
    transform: { m00: m.e / det, m01: -m.b / det, m02: (m.b * m.f - m.c * m.e) / det, m10: -m.d / det, m11: m.a / det, m12: (m.c * m.d - m.a * m.f) / det } };
}
const down = (list, y0 = 0, y1 = 1) => gradient('GRADIENT_LINEAR', [[0.5, y0], [0.5, y1], [0, y0]], list);
const spot = list => gradient('GRADIENT_RADIAL', [[0.5, 0.5], [1, 0.5], [0.5, 1]], list);

// ---- paths: SVG's M L H V C A Z, relative to nothing, as cubics --------------------------

const numbers = s => (s.match(/-?\d*\.?\d+/g) || []).map(Number);

// the circle's arc between two points (never more than half a turn here)
function centreOf([x0, y0], [x1, y1], r, sweep) {
  const [dx, dy] = [x1 - x0, y1 - y0], d = Math.hypot(dx, dy), h = Math.sqrt(Math.max(0, r * r - d * d / 4)) * (sweep ? 1 : -1);
  return [(x0 + x1) / 2 - (dy / d) * h, (y0 + y1) / 2 + (dx / d) * h];
}
function arcAt(from, to, r, sweep) {
  const [cx, cy] = centreOf(from, to, r, sweep);
  const a0 = Math.atan2(from[1] - cy, from[0] - cx);
  let turn = Math.atan2(to[1] - cy, to[0] - cx) - a0;
  if (sweep && turn < 0) turn += 2 * Math.PI;
  if (!sweep && turn > 0) turn -= 2 * Math.PI;
  return { c: [cx, cy], r, a0, turn };
}
// the part t0..t1 of an arc as cubics, without its first point
function arcCubics({ c: [cx, cy], r, a0, turn }, t0 = 0, t1 = 1) {
  const from = a0 + turn * t0, whole = turn * (t1 - t0), n = Math.max(1, Math.ceil(Math.abs(whole) / (Math.PI / 4))), step = whole / n, k = (4 / 3) * Math.tan(step / 4) * r;
  const out = [];
  for (let i = 0; i < n; i++) {
    const [a, b] = [from + i * step, from + (i + 1) * step];
    out.push(['C', cx + r * Math.cos(a) - k * Math.sin(a), cy + r * Math.sin(a) + k * Math.cos(a), cx + r * Math.cos(b) + k * Math.sin(b), cy + r * Math.sin(b) - k * Math.cos(b), cx + r * Math.cos(b), cy + r * Math.sin(b)]);
  }
  return out;
}
const onArc = ({ c: [cx, cy], r, a0, turn }, t) => [cx + r * Math.cos(a0 + turn * t), cy + r * Math.sin(a0 + turn * t)];

function parse(d) {
  const out = [];
  let at = [0, 0];
  for (const [, c, rest] of d.matchAll(/([MLHVCAZ])([^MLHVCAZ]*)/g)) {
    const v = numbers(rest);
    if (c === 'Z') out.push(['Z']);
    else if (c === 'A') {
      const to = [v[5], v[6]];
      out.push(...arcCubics(arcAt(at, to, v[0], v[4] === 1)));
      at = to;
    } else if (c === 'C') for (let i = 0; i < v.length; i += 6) { out.push(['C', ...v.slice(i, i + 6)]); at = v.slice(i + 4, i + 6); }
    else { at = c === 'H' ? [v[0], at[1]] : c === 'V' ? [at[0], v[0]] : v; out.push([c === 'M' ? 'M' : 'L', ...at]); }
  }
  return out;
}

// the box of a path: its points and, for a cubic, some between them
function boxOf(path) {
  const xs = [], ys = [];
  let at = [0, 0];
  for (const [c, ...v] of path) {
    if (c === 'Z') continue;
    if (c === 'C') for (let i = 1; i < 24; i++) {
      const t = i / 24, u = 1 - t;
      [[0, xs], [1, ys]].forEach(([k, l]) => l.push(u * u * u * at[k] + 3 * u * u * t * v[k] + 3 * u * t * t * v[2 + k] + t * t * t * v[4 + k]));
    }
    at = v.slice(-2);
    xs.push(at[0]);
    ys.push(at[1]);
  }
  const [x, y] = [Math.min(...xs), Math.min(...ys)];
  return { x, y, w: Math.max(...xs) - x, h: Math.max(...ys) - y };
}

// ---- the logo ------------------------------------------------------------------------------

const ARCS = [
  { outer: [[227.8, 72.6], [370, 327.3], 171.2], inner: [[227, 90.1], [353.4, 318], 153.3], line: [158.6, 163.9, 321.2, 350.3],
    colours: ['#44ebfb', '#3dd0fd', '#34adfc', '#2880fb', '#245cfb', '#5e4cfa', '#9544fa', '#ba43fb', '#db44fc'] },
  { outer: [[366.3, 325], [87.8, 324.8], 156.8], inner: [[348.7, 315.5], [104.7, 315.7], 139.3], line: [352.7, 343.6, 205.8, 224.6],
    colours: ['#bb3ffb', '#9145fa', '#6b48fa', '#444efa', '#255afb', '#2469fb', '#2a83fb', '#2f9afc', '#35b2fc'] },
  { outer: [[84.1, 327.6], [227.5, 73.6], 166.2], inner: [[99.7, 318], [227.3, 91.4], 148.5], line: [229.9, 256.5, 180.8, 81.8],
    colours: ['#39c0fc', '#3dd1fd', '#41e0fd', '#44ebfd', '#47f4fd', '#48f9fd', '#48f9fc', '#48f8fc', '#48f9fc'] },
];
const OUTLINE = [[[227.5, 81.4], [361.7, 322.7], 162.2], [[357.5, 320.4], [96.3, 320.3], 148], [[91.8, 322.8], [227.4, 82.5], 157.4]];
const NODES = [
  { at: [227.4, 82.6], r: 27.2, line: [243.7, 104.3, 211.1, 60.9], colours: ['#44eafc', '#47f5fc'] },
  { at: [93, 322.1], r: 26.7, line: [118.6, 329.5, 67.4, 314.7], colours: ['#287bfb', '#2a84fb'] },
  { at: [360.7, 322.1], r: 26.9, line: [377.9, 342.8, 343.5, 301.4], colours: ['#ab27fb', '#b436fb'] },
];
const CREAM = 'M233.2 313 C237.8 296.5 246.6 285.6 257.2 278.7 C267.5 272 280 268.2 296 267.2 V290 C295 304 284 313 270 313 Z';
const ORANGE = 'M158 239.4 C167.5 231.6 174 227.6 181 226 C205.2 221.6 222.6 209.4 228 186 H181 C168 187 158 199 158 211.5 Z';
const CHIP = `M153.4 167 C153.4 158.4 159.6 151.8 168 151.8 C172.8 151.8 176.3 153.3 180.2 157 L203.4 180.4 H251.9 L274.6 157.1 C278.4 153.3 282 151.8 286.6 151.8 C295 151.8 301.6 158.4 301.6 167 V286 C301.6 305 287 319.3 269.6 319.3 H186.2 C168 319.3 153.4 305 153.4 285.5 Z
  M163.5 219.4 C163.5 203.6 175 190.5 190.8 190.5 H264.6 C280 190.5 291.7 203.3 291.7 218.3 V282.6 C291.7 297.6 280.5 309.2 266.5 309.2 H188.8 C174.5 309.2 163.5 297.4 163.5 284 Z
  M164.4 194.2 V174 C164.8 167.6 166.6 164 169.8 164 C172 164 173.6 165 175.2 166.5 L189.6 181.4 C180.5 182.4 170.5 187.4 164.4 194.2 Z
  M290.2 193.6 V173 C289.6 167 288 164 285 164 C282.8 164 281.2 165 279.6 166.7 L265.2 181.6 C274 182.4 283.5 186.5 290.2 193.6 Z`;
const PINS = [[126.9, 219.1, 21.9, 12.2, 6], [126.9, 245.1, 21.9, 12.2, 6], [126.9, 271.3, 21.9, 12, 6], [306.4, 219.1, 21.3, 12.2, 6], [306.4, 245.1, 21.3, 12.2, 6], [306.4, 271.3, 21.3, 12, 6],
  [194.3, 325, 12, 20.2, 5.4], [221.4, 325, 12.3, 20.2, 5.4], [248.6, 325, 12.2, 20.2, 5.4]];
const EYE = [[196.4, 237.3, 12.5, 24.3], [246.7, 237.3, 12.7, 24.3]];
const ZZZ = [[220, 161.7, 229.3, 172.3], [230, 141.7, 241.3, 154.8], [242, 117.7, 255.8, 133.3]];
const WHITE = '#fcfcfe';

module.exports = (A, msg, pathBlob, key) => {
  const { frame, ellipse, rect, base, solid } = A;
  const c = h => { const { r, g, b } = rgba(h); return [r, g, b]; };

  // A frame around what `draw` puts into it, in whole pixels. harry keeps what does not change as a
  // texture as large as its frame: as large as the screen, a dozen of them fill the memory it has
  // for that, and it makes them all again in every frame.
  function fitted(parent, name, draw, extra) {
    const f = frame(parent, name, 0, 0, parent.size.x, parent.size.y, extra);
    draw(f);
    const of = msg.nodeChanges.filter(n => n.parentIndex && key(n.parentIndex.guid) === key(f.guid)), edge = 2;
    const [x0, y0] = ['m02', 'm12'].map(m => Math.floor(Math.min(...of.map(n => n.transform[m]))) - edge);
    const [x1, y1] = [['m02', 'x'], ['m12', 'y']].map(([m, d]) => Math.ceil(Math.max(...of.map(n => n.transform[m] + n.size[d]))) + edge);
    of.forEach(n => { n.transform = { ...n.transform, m02: n.transform.m02 - x0, m12: n.transform.m12 - y0 }; });
    f.transform = { ...f.transform, m02: x0, m12: y0 };
    f.size = { x: x1 - x0, y: y1 - y0 };
    return f;
  }

  // the logo in a square of `size` at x, y of `parent`
  function logo(parent, x, y, size) {
    const s = size / BOX, X = v => x + (v - LEFT) * s, Y = v => y + (v - TOP) * s;
    const shape = (to, name, path, fill, extra, rule = 'NONZERO') => {
      const b = boxOf(path), d = path.map(([cmd, ...v]) => cmd + v.map((n, i) => ((n - (i % 2 ? b.y : b.x)) * s).toFixed(3)).join(' ')).join(' ');
      (msg.blobs = msg.blobs || []).push(pathBlob(d));
      return base(to, 'VECTOR', name, X(b.x), Y(b.y), b.w * s, b.h * s, { fillPaints: [typeof fill === 'function' ? fill(b) : solid(c(fill))], fillGeometry: [{ windingRule: rule, commandsBlob: msg.blobs.length - 1, styleID: 0 }], ...extra });
    };
    // a gradient along a line of the logo, for a shape with the box b
    const along = (line, colours) => b => {
      const [x0, y0, x1, y1] = line, u = ([px, py]) => [(px - b.x) / b.w, (py - b.y) / b.h];
      return gradient('GRADIENT_LINEAR', [[x0, y0], [x1, y1], [x0 - (y1 - y0), y0 + (x1 - x0)]].map(u), colours.map((h, i) => [i / (colours.length - 1), h]));
    };
    const disc = (to, name, [cx, cy], r, fill, extra) => ellipse(to, name, X(cx - r), Y(cy - r), 2 * r * s, 2 * r * s, null, { fillPaints: [typeof fill === 'function' ? fill({ x: cx - r, y: cy - r, w: 2 * r, h: 2 * r }) : solid(c(fill))], ...extra });
    // a part of the logo as a frame of its own, as large as what is in it
    const layer = (name, draw, extra) => fitted(parent, name, draw, extra);
    // a band between an outer and an inner arc
    const band = (outer, inner) => [['M', ...onArc(outer, 0)], ...arcCubics(outer), ['L', ...onArc(inner, 1)], ...arcCubics(inner, 1, 0), ['Z']];
    const thin = ([from, to, r]) => {
      const mid = arcAt(from, to, r, true);
      return band({ ...mid, r: r + 0.8 }, { ...mid, r: r - 0.8 });
    };

    layer('#audience/outline', to => OUTLINE.forEach(o => shape(to, 'Outline', thin(o), '#5f74c4')), { opacity: 0.75 });
    const arcs = ARCS.map(a => ({ ...a, o: arcAt(...a.outer.slice(0, 2), a.outer[2], true), i: arcAt(...a.inner.slice(0, 2), a.inner[2], true) }));
    points(parent, x, y, size);
    layer('#audience/ring', to => arcs.forEach(a => shape(to, 'Arc', band(a.o, a.i), along(a.line, a.colours))), { opacity: 0 });
    layer('Dark lights', to => NODES.forEach(n => {
      disc(to, 'Dark light', n.at, 26.6, '#131c46');
      disc(to, 'Dark light centre', n.at, 14.8, '#2a3566');
    }));
    NODES.forEach((n, i) => layer(`#audience/node-${i + 1}`, to => {
      disc(to, 'Light', n.at, n.r, along(n.line, n.colours));
      disc(to, 'Light centre', n.at, 15, WHITE);
    }, { opacity: 0 }));
    layer('Cat', to => {
      shape(to, 'Orange patch', parse(ORANGE), '#f8911f');
      shape(to, 'Cream patch', parse(CREAM), '#fce7c1');
      shape(to, 'Chip', parse(CHIP), WHITE, {}, 'ODD');
      PINS.forEach(([px, py, w, h, r]) => rect(to, 'Pin', X(px), Y(py), w * s, h * s, c(WHITE), Math.min(r, w / 2, h / 2) * s));
    });
    // the eyes: a short flat stroke that grows to the logo's
    for (let k = 0; k < EYES; k++) {
      const open = k / (EYES - 1);
      layer(`#audience/eyes-${k + 1}`, to => EYE.forEach(([ex, ey, w, h]) => {
        const tall = 4.8 + (h - 4.8) * open, wide = 15.3 + (w - 15.3) * open;
        rect(to, 'Eye', X(ex + (w - wide) / 2), Y(254.4 + (ey + h / 2 - 254.4) * open - tall / 2), wide * s, tall * s, c(WHITE), Math.min(wide, tall) / 2 * s);
      }), { opacity: k ? 0 : 1 });
    }
    ZZZ.forEach(([x0, y0, x1, y1], i) => {
      const t = 2.6, d = 1.4 * t;
      const z = [[x0, y0], [x1, y0], [x1, y0 + t], [x0 + d, y1 - t], [x1, y1 - t], [x1, y1], [x0, y1], [x0, y1 - t], [x1 - d, y0 + t], [x0, y0 + t]];
      shape(parent, `#audience/z-${i + 1}`, [...z.map((q, k) => [k ? 'L' : 'M', ...q]), ['Z']], '#b9c6ff', { opacity: 0.6 });
    });
  }

  // the ring's colour at an angle from its centre
  function colourAt(turn) {
    const p = [CENTRE[0] + RADIUS * Math.cos(turn), CENTRE[1] + RADIUS * Math.sin(turn)];
    const onIt = ({ a0, turn: t, c: [cx, cy] }) => { const a = Math.atan2(p[1] - cy, p[0] - cx); return ((a - a0) % (2 * Math.PI) + 2 * Math.PI) % (2 * Math.PI) <= t; };
    const { line: [x0, y0, x1, y1], colours } = ARCS.find(a => onIt(arcAt(a.outer[0], a.outer[1], a.outer[2], true))) || ARCS[0];
    const t = Math.max(0, Math.min(1, ((p[0] - x0) * (x1 - x0) + (p[1] - y0) * (y1 - y0)) / ((x1 - x0) ** 2 + (y1 - y0) ** 2))) * (colours.length - 1);
    const [l, r] = [colours[Math.floor(t)], colours[Math.ceil(t)]].map(c);
    return l.map((v, i) => v + (r[i] - v) * (t % 1));
  }

  // the points of light: warm as the lights of the seats, and what comes over the warm light on
  // the way: a drop of the ring's colour where it ends, as wide as the ring. The drop is no part of
  // the light but flies over it. Each is in the middle of a frame too wide for a texture (WIDE): as
  // small ones all 96 would get theirs in the same frame, which takes longer to make than to draw
  function points(parent, x, y, size) {
    const s = size / BOX, P = 40, drop = 18.5 * s;
    for (let i = 0; i < POINTS; i++) {
      const turn = ((i + 0.5) / POINTS) * 2 * Math.PI, colour = colourAt(turn);
      const [px, py] = [x + (CENTRE[0] + RADIUS * Math.cos(turn) - LEFT) * s, y + (CENTRE[1] + RADIUS * Math.sin(turn) - TOP) * s];
      const flying = (name, d) => frame(parent, `#audience/${name}-${i + 1}`, px - WIDE / 2, py - d / 2, WIDE, d, { opacity: 0 });
      ellipse(flying('point', P), 'Warm light', (WIDE - P) / 2, 0, P, P, null, { fillPaints: [spot([[0, '#fffaf0'], [0.16, '#fff0cf'], [0.26, '#ffdca08c'], [0.55, '#ffcf8a2a'], [1, '#ffcf8a00']])] });
      rect(flying('drop', drop), 'Drop', (WIDE - drop) / 2, 0, drop, drop, colour, drop / 2);
    }
  }

  // ---- the sky: the whole screen, `low` where the light may begin, `horizon` where the land does
  function sky(s, { w, h, low, horizon, kept }) {
    // The parts of the sky are plain shapes, quick to draw, and as textures of the screen's size
    // they would take the place of all others: so they are too wide for one, and the screen cuts
    // them off
    const side = (WIDE - w) / 2;
    const wide = (name, extra) => frame(s, name, -side, 0, WIDE, h, extra);
    const sheet = (name, paint, extra) => rect(s, name, -side, 0, WIDE, h, null, 0, { fillPaints: [paint], ...extra });
    const y = v => v / h;
    sheet('#audience/dark', down([[0.2, '#01051e'], [y(low), '#0a1238'], [y(horizon), '#141e52'], [1, '#141e52']]));
    const stars = wide('#audience/stars');
    for (let i = 0; i < 140; i++) {
      const size = 2 + ((i * 7) % 3) * 0.7, [sx, sy] = [((i * 61.8034) % 100) / 100 * w, (((i * 37.7) % 71) + 1) / 72 * (low - 20)];
      if (kept.some(([x0, y0, x1, y1]) => sx + size > x0 && sx < x1 && sy + size > y0 && sy < y1)) continue;
      rect(stars, 'Star', side + sx, sy, size, size, [1, 1, 1], size / 2, { opacity: 0.35 + ((i * 13) % 7) / 11 });
    }
    sheet('#audience/dawn', down([[0, '#0b1140'], [y(low - 65), '#1b1c5c'], [y(low), '#3d2a72'], [y(horizon - 17), '#b04a5c'], [y(horizon + 8), '#e8773f'], [1, '#e8773f']]), { opacity: 0 });
    sheet('#audience/day', down([[0, '#04306b'], [y(low + 9), '#053a78'], [y(horizon - 16), '#5fa9de'], [y(horizon + 8), '#ffeecb'], [1, '#ffeecb']]), { opacity: 0 });
    // the light of the sun along the horizon: the rim of a circle far wider than the screen, whose
    // middle is deep under the land. harry draws a radial paint as a circle, whatever the node's
    // shape, so a flat ellipse would show its edge
    const glow = frame(s, '#audience/glow', 0, 0, w, h, { opacity: 0 }), r = SUN + 230, rim = t => 1 - (230 * t) / r;
    ellipse(glow, 'Sunlight', w / 2 - r, horizon - 230, 2 * r, 2 * r, null, { fillPaints: [spot([[0, '#fff6dc'], [rim(1), '#fff6dc'], [rim(0.8), '#fff0cfd0'], [rim(0.6), '#ffe9b88c'], [rim(0.4), '#ffe2a84a'], [rim(0.2), '#ffdc9c18'], [1, '#ffd89400']])] });
    [['#audience/land', '#04081e', 1], ['#audience/land-dawn', '#543e76', 0], ['#audience/land-day', '#f0f6fc', 0]].forEach(([name, colour, opacity]) =>
      ellipse(wide(name, { opacity }), 'Land', side - 0.4 * w, horizon, 1.8 * w, 2 * (h - horizon) + 40, c(colour)));
  }

  // a light of a seat: a point with its shine
  const shine = kind => spot(kind === 'warm' ? [[0, '#fffbe8'], [0.24, '#ffd45e'], [0.34, '#ffb92eb0'], [0.6, '#ffab1c38'], [1, '#ffab1c00']]
    : [[0, '#ffffff'], [0.2, '#dfe9ff'], [0.32, '#a9c4ff99'], [0.6, '#7f9fff2e'], [1, '#7f9fff00']]);

  return { logo, sky, shine, fitted };
};

// the opacities of the day, for the designer's frame (the app has the way there: src/dawn.rs)
module.exports.DAY = Object.fromEntries([
  ...['stars', 'bar', 'outline', 'eyes-1', 'z-1', 'z-2', 'z-3'].map(n => [n, 0]),
  ...['dawn', 'day', 'glow', 'land-dawn', 'land-day', 'ring', 'node-1', 'node-2', 'node-3', `eyes-${EYES}`, 'warm'].map(n => [n, 1]),
].map(([n, opacity]) => [`#audience/${n}`, opacity]));
