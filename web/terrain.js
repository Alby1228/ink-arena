// The same translucent cuts and ink outlines as the dark 墨峡 map study.
// Only the distant skyline and paper flecks are drawn in frame coordinates.
const paper = "#3c3431";
const chalk = "#fffef9";
const pine = "#78e6a8";
const river = "#85c2ff";

function brushSeed(seed = 583) {
  return () => (seed = seed * 16807 % 2147483647) / 2147483647;
}

function spot(ctx, x, y, rx, ry, color, alpha) {
  ctx.beginPath();
  ctx.ellipse(x, y, rx, ry, 0, 0, Math.PI * 2);
  ctx.globalAlpha = alpha;
  ctx.fillStyle = color;
  ctx.fill();
}

function fill(ctx, path, color, alpha) {
  ctx.globalAlpha = alpha;
  ctx.fillStyle = color;
  ctx.fill(path);
}

function line(ctx, path, color, width, alpha) {
  ctx.globalAlpha = alpha;
  ctx.strokeStyle = color;
  ctx.lineWidth = width;
  ctx.stroke(path);
}

const crest = "M-67 2 Q-52 -14 -45 -19 L-37 -34 -31 -33 -25 -51 -19 -55 -11 -74 -8 -70 0 -85 9 -73 14 -72 20 -54 28 -46 37 -23 41 -27 61 -2";
const ridge = new Path2D(crest);
const rock = new Path2D(crest + " Q10 9 -67 2Z");
const face = new Path2D("M0 -85L-6 -58 -1 -61 -19 -12 -8 -16 -24 1 62 0 41 -27 37 -23 28 -46 20 -54 14 -72 9 -73Z");

function peak(ctx, rand, x, y, scale, height, opacity) {
  ctx.save();
  ctx.translate(x, y);
  ctx.scale(scale, height);
  fill(ctx, rock, chalk, .066 * opacity);
  fill(ctx, face, chalk, .09 * opacity);
  line(ctx, ridge, chalk, 1.2, .39 * opacity);
  for (let i = 0; i < 19; i++) {
    const slope = rand() * 64;
    const sx = slope * .61 + rand() * 5, sy = slope - 78;
    ctx.beginPath();
    ctx.moveTo(sx, sy);
    ctx.quadraticCurveTo(sx + rand() * 14 - 4, sy + 12,
      sx + rand() * 16 - 3, sy + 10 + rand() * 12);
    ctx.strokeStyle = chalk;
    ctx.lineWidth = rand() * 2 + .35;
    ctx.globalAlpha = (.12 + rand() * .12) * opacity;
    ctx.stroke();
  }
  for (let i = 0; i < 24; i++) {
    const r = .5 + rand() * 2;
    spot(ctx, rand() * 80 - 40, rand() * 10 - 8, r, r, chalk, .22 * opacity);
  }
  ctx.restore();
}

function range(ctx, rand, x, y, scale, opacity, rise = 1) {
  ctx.save();
  ctx.translate(x, y);
  ctx.scale(scale, scale * rise);
  peak(ctx, rand, -39, -9, -.64, .64, opacity);
  peak(ctx, rand, 29, -8, -.82, .82, opacity);
  peak(ctx, rand, 0, 0, 1, 1, opacity);
  ctx.restore();
}

function outskirts(ctx, rand, { width, height, left, spanX }, { map, terrain }) {
  ctx.save();
  ctx.scale(width / 760, height / 440);
  for (let i = 0; i < 1250; i++) {
    const r = .25 + rand() * .89;
    spot(ctx, rand() * 760, rand() * 440, r, r, chalk, .032 + rand() * .049);
  }
  // Place the large outcrops on the broader bank at either edge of this map.
  const edge = bend => (left + spanX * (bend?.x ?? map.width / 2) / map.width) * 760 / width;
  const north = edge(terrain.river[0]), south = edge(terrain.river.at(-1));
  const high = north + (north > 380 ? -138 : 138);
  const low = south + (south > 380 ? -119 : 119);
  const skyline = [
    [6, 63, 1.1], [108, 43, .82], [north > 380 ? 166 : 589, 34, .55],
    [high, 47, 1.13], [high + Math.sign(north - high) * 45, 39, .74],
    [645, 43, .85], [767, 99, 1.08], [772, 162, .74], [767, 342, .61],
    [29, 436, .78], [129, 473, 1.05], [low, 463, .79],
    [610, 461, .87], [757, 466, 1.38],
  ];
  for (const [x, y, s] of skyline) range(ctx, rand, x, y, s, .95);
  ctx.restore();
}

function mountain(ctx, rand, { x, y, radius }, aspect) {
  const s = radius / 71;
  range(ctx, rand, x, y + radius * .51, s, 1, 1.12 * aspect);
  // A smaller overlapping shoulder on the near slope.
  range(ctx, rand, x + (rand() - .5) * radius * .85, y + radius * .72, s * .63, .8, aspect);
}

const needles = new Path2D("M0 -23L-6 -13 -2 -14 -8 -7 -3 -9 -11 -1 0 -4 10 -1 4 -9 7 -7 2 -15 5 -13Z");
const trunk = new Path2D("M0 3V-20");
const branches = new Path2D("M0 -20L-3 -13 0 -15 -4 -8 0 -10 -5 -4");
const charred = new Path2D("M-1 2L0 -7L-2 -18M0 -7L4 -11L5 -14M-1 -11L-5 -14L-6 -17");

function forest(ctx, rand, { x, y, radius }, aspect, burned, unit) {
  const trees = [];
  const count = Math.round(radius * .31 / unit);
  spot(ctx, x, y + radius * .16, radius, radius * .84, burned ? "#211614" : pine, burned ? .76 : .07);
  if (burned) spot(ctx, x, y + radius * .16, radius * .74, radius * .61, "#eb592b", .18);
  for (let i = 0; i < count; i++) {
    const a = i * 2.4 + rand() * .65;
    const d = Math.sqrt(i / count) * radius;
    trees.push([x + d * Math.cos(a) * .88, y + radius * .23 + d * Math.sin(a) * .69,
      (.62 + rand() * .78) * radius / 41]);
  }
  trees.sort((a, b) => a[1] - b[1]);
  for (const [sx, sy, s] of trees) {
    ctx.save();
    ctx.translate(sx, sy);
    ctx.scale(s, s * aspect);
    const tint = rand();
    if (burned) {
      line(ctx, charred, "#130f10", 2.4, .94);
      line(ctx, charred, "#c4a494", .85, .72);
      spot(ctx, 1, .4, 2, 1.2, "#ff9a59", .55 + tint * .43);
      spot(ctx, 4, -4 - 8 * tint, .85, 1.2, "#f07136", .86);
    } else {
      line(ctx, trunk, chalk, 1.2, .58);
      fill(ctx, needles, pine, .46 + tint * .27);
      line(ctx, branches, paper, 1, .39);
    }
    ctx.restore();
  }
}

function water(ctx, { river: bends, river_width: w }, overscan) {
  if (bends.length < 2) return;
  // Interpolate through each server bend, including all crossing centres.
  // Short tangents soften the corner without drifting away from either bank.
  const channel = new Path2D();
  const first = bends[0], last = bends.at(-1);
  channel.moveTo(first.x, first.y - overscan);
  channel.lineTo(first.x, first.y);
  for (let i = 1; i < bends.length; i++) {
    const a = bends[i - 1], b = bends[i];
    const prev = bends[i - 2] ?? b, next = bends[i + 1] ?? a;
    const dy = (b.y - a.y) * .3;
    channel.bezierCurveTo(a.x + (b.x - prev.x) * .15, a.y + dy,
      b.x - (next.x - a.x) * .15, b.y - dy, b.x, b.y);
  }
  channel.lineTo(last.x, last.y + overscan);
  line(ctx, channel, river, w * 1.7, .07);
  line(ctx, channel, river, w * 1.25, .22);
  line(ctx, channel, river, w, .20);
  for (const side of [-1, 1]) {
    ctx.save();
    ctx.translate(side * w * .55, 0);
    ctx.setLineDash([2, .4, .8, .2].map(v => v * w));
    line(ctx, channel, river, w * .08, .54);
    ctx.translate(-side * w * .28, 0);
    ctx.setLineDash([1, .64, .32, .56].map(v => v * w));
    line(ctx, channel, paper, w * .08, .54);
    ctx.restore();
  }
}

function crossing(ctx, { a, b }, type, unit) {
  const length = Math.hypot(b.x - a.x, b.y - a.y) / unit;
  ctx.save();
  ctx.translate(a.x, a.y);
  ctx.rotate(Math.atan2(b.y - a.y, b.x - a.x));
  ctx.scale(unit, unit);
  if (type === "ford") {
    // A pontoon on another ford must not rearrange these stepping stones.
    const rand = brushSeed(Math.round(a.x + 997 * a.y));
    for (let i = 0; i < 6; i++) {
      const r = 2 + rand() * 2;
      spot(ctx, (i + 1) * length / 7, rand() * 5 - 2, r, r, chalk, .29);
    }
  } else if (type === "blocked") {
    for (const sign of [1, -1]) {
      ctx.save();
      ctx.translate(sign === 1 ? 0 : length, 0);
      ctx.scale(sign, 1);
      const edge = length * .32;
      const remnant = new Path2D(`M0 -6H${edge}l-4 4 6 5 -5 3H0Z`);
      fill(ctx, remnant, "#281c16", .95);
      line(ctx, remnant, "#b99a87", 1.4, 1);
      line(ctx, new Path2D(`M0 -8H${edge + 2}M0 8H${edge - 2}M3 -10V10`), "#e2b4a0", 2, .88);
      ctx.restore();
    }
    ctx.translate(length / 2, 0);
    const cross = new Path2D("M-5 -5L5 5M-5 5L5 -5");
    line(ctx, cross, "#322220", 5, .9);
    line(ctx, cross, "#ff876b", 2.5, 1);
  } else {
    const color = type === "bridge" ? chalk : "#f8c784";
    const deck = new Path2D();
    deck.rect(0, -6, length, 12);
    fill(ctx, deck, paper, .96);
    line(ctx, deck, color, 1.8, .96);
    const slats = new Path2D();
    for (let x = 3; x < length; x += 5) {
      slats.moveTo(x, -5);
      slats.lineTo(x, 5);
    }
    line(ctx, slats, color, 1.3, .69);
    if (type === "bridge") {
      const rails = new Path2D();
      for (const y of [-8, 8]) {
        rails.moveTo(-3, y);
        rails.lineTo(length + 3, y);
      }
      for (const x of [2, length - 2]) {
        rails.moveTo(x, -10);
        rails.lineTo(x, 10);
      }
      line(ctx, rails, color, 2.2, .88);
    }
  }
  ctx.restore();
}

export function paintTerrain(ctx, snapshot, geometry) {
  const { terrain, map } = snapshot;
  const { width, height, left, top, spanX, spanY, labelScale = 1 } = geometry;
  const unit = map.width / 960;
  ctx.clearRect(0, 0, width, height);
  if (!terrain) return;
  ctx.save();
  ctx.lineJoin = ctx.lineCap = "round";
  ctx.fillStyle = paper;
  ctx.fillRect(0, 0, width, height);
  outskirts(ctx, brushSeed(), geometry, snapshot);
  ctx.translate(left, top);
  ctx.scale(spanX / map.width, spanY / map.height);
  const rand = brushSeed();
  // Keep individual peaks and pines recognisable on portrait and ultrawide views.
  const aspect = Math.max(.78, Math.min(1.08, spanX * map.height / (spanY * map.width)));
  for (const zone of terrain.mountains) mountain(ctx, rand, zone, aspect);
  terrain.forests.forEach((zone, i) => forest(ctx, rand, zone, aspect, terrain.burned_forests?.includes(i), unit));
  water(ctx, terrain, map.height);
  terrain.bridges.forEach((bridge, i) =>
    crossing(ctx, bridge, terrain.blocked_bridges?.includes(i) ? "blocked" : "bridge", unit));
  terrain.fords.forEach((ford, i) =>
    crossing(ctx, ford, snapshot.pontoons?.some(p => p.ford === i) ? "pontoon" : "ford", unit));
  ctx.restore();

  // Fixed-size bank captions sit below live troop and combat overlays.
  if (width * labelScale < 740) return;
  ctx.save();
  ctx.font = '600 ' + 13 / labelScale + 'px "Songti SC", "Noto Serif CJK SC", serif';
  ctx.textAlign = "center";
  ctx.lineWidth = 4 / labelScale;
  ctx.lineJoin = "round";
  ctx.strokeStyle = "#302d2bcc";
  function caption({ a, b }, name, color) {
    const x = left + spanX * (a.x + b.x) / (2 * map.width);
    const y = top + spanY * (a.y + b.y) / (2 * map.height) - 15 * unit * spanY / map.height;
    ctx.strokeText(name, x, y);
    ctx.fillStyle = color;
    ctx.fillText(name, x, y);
  }
  terrain.bridges.forEach((bridge, i) => {
    const blocked = terrain.blocked_bridges?.includes(i);
    caption(bridge, (i ? "南桥" : "北桥") + (blocked ? "已断" : ""), blocked ? "#ff9e81" : "#dfdbd1");
  });
  terrain.fords.forEach((ford, i) => {
    if (!snapshot.pontoons?.some(p => p.ford === i)) caption(ford, "浅滩", river);
  });
  ctx.restore();
}
