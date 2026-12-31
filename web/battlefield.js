import { paintTerrain } from "./terrain.js";
import { fortScale, mapZoom } from "./map-scale.js";

// Keep expensive ink washes and line of sight off the animation canvas.
const field = document.getElementById("atlas-field");
const world = document.getElementById("map-world");
const layer = document.getElementById("camp-layer");
const canvas = document.getElementById("marks");
const context = canvas.getContext("2d");
const relief = makeLayer();
const fog = makeLayer();
const reducedMotion = matchMedia("(prefers-reduced-motion: reduce)");
const circle = Math.PI * 2;
const soldierSprites = new Map();
const numbers = new Intl.NumberFormat("zh-CN");

export function colorOf(faction) {
  return /^#[0-9a-f]{6}$/i.test(faction?.color ?? "") ? faction.color : "#cfc5bc";
}

let geometry;
let campLabels;
let scene;
let motion;
let reliefKey;
let fogKey;
let running = false;
let animation = 0;
let visualTime = 0;
let panX = 0, panY = 0;
let lastFrame = null;
let formations = [];
const impacts = new Map();

function makeLayer() {
  const canvas = document.createElement("canvas");
  canvas.setAttribute("aria-hidden", "true");
  canvas.style.cssText = "position:absolute;inset:0;width:100%;height:100%;z-index:-2;pointer-events:none";
  world.append(canvas);
  return canvas.getContext("2d");
}

function updateBackdrop(snapshot) {
  if (!geometry || !snapshot) return;
  const key = JSON.stringify([snapshot.match_id, !!snapshot.terrain, snapshot.pontoons?.map(p => p.ford),
    snapshot.terrain?.blocked_bridges, snapshot.terrain?.burned_forests]);
  if (reliefKey !== key) {
    paintTerrain(relief, snapshot, geometry);
    reliefKey = key;
  }
  const masked = snapshot.view && snapshot.view !== "public";
  const visibility = masked ? JSON.stringify(snapshot.vision ?? []) : "";
  if (fogKey === visibility) return;
  fogKey = visibility;
  const { width, height, left, top, spanX, spanY } = geometry;
  fog.clearRect(0, 0, width, height);
  if (!masked) return;
  fog.save();
  fog.fillStyle = "#0f1014a6";
  fog.fillRect(0, 0, width, height);
  fog.translate(left, top);
  fog.scale(spanX / snapshot.map.width, spanY / snapshot.map.height);
  fog.globalCompositeOperation = "destination-out";
  for (const { x, y, radius } of snapshot.vision ?? []) {
    const outer = radius + 34;
    const fade = fog.createRadialGradient(x, y, Math.max(0, radius - 28), x, y, outer);
    fade.addColorStop(0, "#000");
    fade.addColorStop(1, "transparent");
    fog.fillStyle = fade;
    fog.fillRect(x - outer, y - outer, 2 * outer, 2 * outer);
  }
  fog.restore();
}

// The static relief and fog can be reused when panning. Increase resolution in
// steps on zoom and cap texture size on large and high-DPI displays.
function sizeBackdrop() {
  if (!geometry) return;
  const { width, height, ratio } = geometry;
  if (!width || !height) return;
  const labelScale = Math.round(mapZoom() * 2) / 2;
  if (geometry.labelScale !== labelScale) {
    geometry.labelScale = labelScale;
    reliefKey = null;
  }
  const res = Math.min(ratio * Math.ceil(mapZoom()), 4096 / Math.max(width, height),
    Math.sqrt(6400000 / (width * height)));
  const w = Math.round(width * res), h = Math.round(height * res);
  if (relief.canvas.width !== w || relief.canvas.height !== h) {
    for (const painter of [relief, fog]) {
      painter.canvas.width = w;
      painter.canvas.height = h;
      painter.setTransform(res, 0, 0, res, 0, 0);
    }
    reliefKey = fogKey = null;
  }
  updateBackdrop(scene?.snapshot);
}

function measure() {
  const width = field.clientWidth;
  const height = field.clientHeight;
  const ratio = Math.min(window.devicePixelRatio || 1, 2);
  canvas.width = Math.round(width * ratio);
  canvas.height = Math.round(height * ratio);
  const size = parseFloat(getComputedStyle(layer).getPropertyValue("--camp"));
  geometry = {
    width, height, ratio, radius: size / 2, small: size < 28,
    left: layer.offsetLeft, top: layer.offsetTop, spanX: layer.clientWidth, spanY: layer.clientHeight,
  };
  reliefKey = fogKey = campLabels = null;
  sizeBackdrop();
  requestPaint();
}

// Keep the animated layer the size of the viewport even at 5× zoom, so a
// moving soldier never requires clearing a bitmap 25 times the screen area.
world.addEventListener("mapchange", ({ detail: { x, y, zoom, resize } }) => {
  panX = x;
  panY = y;
  canvas.style.transformOrigin = "0 0";
  canvas.style.transform = `matrix(${1 / zoom},0,0,${1 / zoom},${-x / zoom},${-y / zoom})`;
  if (resize) {
    campLabels = null;
    sizeBackdrop();
  }
  requestPaint();
});

function campRadius(camp) {
  return geometry.radius * fortScale(camp) + 2.5;
}

function project(point) {
  return {
    x: geometry.left + point.x / scene.snapshot.map.width * geometry.spanX,
    y: geometry.top + point.y / scene.snapshot.map.height * geometry.spanY,
  };
}

function soilRing(x, y, radius, offset) {
  context.beginPath();
  for (let step = 0; step <= 36; step += 1) {
    const angle = step * Math.PI / 18;
    const edge = radius + Math.sin(angle * 5 + offset) * .9 + Math.cos(angle * 3 + offset) * 1.2;
    const pointX = x + Math.cos(angle) * edge;
    const pointY = y + Math.sin(angle) * edge;
    if (step === 0) context.moveTo(pointX, pointY);
    else context.lineTo(pointX, pointY);
  }
  context.closePath();
  context.stroke();
}

// A rider, saddle cloth, bridle, and four alternating hoof strokes, viewed from above.
function horse(ink, swing, color) {
  ink.lineWidth = 1.1;
  ink.strokeStyle = "#d4b07d";
  for (const side of [-1, 1]) {
    for (const leg of [-1, 1]) {
      ink.beginPath();
      ink.moveTo(side, leg * 2);
      ink.lineTo(side * 2.4, leg * 4 + swing * side * 1.8);
      ink.stroke();
    }
  }
  ink.lineWidth = 1.7;
  ink.beginPath();
  ink.moveTo(0, 3);
  ink.quadraticCurveTo(swing * 2, 6, swing, 8);
  ink.stroke();
  ink.fillStyle = "#8c5632";
  ink.beginPath();
  ink.ellipse(0, 0, 2.6, 5.7, 0, 0, circle);
  ink.fill();
  ink.lineWidth = .7;
  ink.stroke();
  ink.beginPath();
  ink.ellipse(0, -5.7, 1.7, 2.6, swing * .12, 0, circle);
  ink.fill();
  ink.stroke();
  ink.fillStyle = "#ffdda8";
  ink.fillRect(-1.4, -6.9, 2.8, .75);
  ink.fillStyle = color;
  ink.fillRect(-3, -.6, 6, 4.4);
}

function soldierFrames(color, carriesFlag, unit) {
  const key = `${color}:${carriesFlag}:${unit}`;
  const cached = soldierSprites.get(key);
  if (cached) return cached;
  const frames = Array.from({ length: 8 }, (_, frame) => {
    const sprite = document.createElement("canvas");
    sprite.width = sprite.height = 60;
    const ink = sprite.getContext("2d");
    const swing = Math.sin(frame * circle / 8);
    ink.setTransform(3, 0, 0, 3, 30, 30);
    ink.lineCap = "round";
    ink.lineJoin = "round";

    ink.fillStyle = "#110e0c66";
    ink.beginPath();
    ink.ellipse(.8, 1.7, 3.8, 4.4, .35, 0, circle);
    ink.fill();

    if (unit === "cavalry") horse(ink, swing, color);
    // Draw boots in counterstep below the tunic. Riders keep their feet in the stirrups.
    ink.strokeStyle = "#b49981";
    ink.lineWidth = 1.35;
    ink.beginPath();
    ink.moveTo(-1, 1);
    ink.lineTo(unit === "cavalry" ? -2.9 : -1.7, unit === "cavalry" ? 1 : 4.1 + swing * 1.32);
    ink.moveTo(1, 1);
    ink.lineTo(unit === "cavalry" ? 2.9 : 1.75, unit === "cavalry" ? 1 : 4.1 - swing * 1.32);
    ink.stroke();

    ink.translate(0, -.47 * Math.abs(swing));
    ink.strokeStyle = color;
    ink.lineWidth = 1.35;
    ink.beginPath();
    ink.moveTo(-2, -1.5);
    ink.lineTo(-3.15, -.15 - swing * .85);
    ink.moveTo(2, -1.5);
    ink.lineTo(3.1, -.4 + swing * .6);
    ink.stroke();

    ink.fillStyle = color;
    ink.strokeStyle = "#181315";
    ink.lineWidth = .58;
    ink.beginPath();
    ink.moveTo(-2.35, -2);
    ink.quadraticCurveTo(0, -3.1, 2.34, -2);
    ink.lineTo(1.85, 1.3);
    ink.lineTo(2.25, 2.5);
    ink.quadraticCurveTo(.2, 3.1, -2.15, 2.43);
    ink.lineTo(-1.78, 1.15);
    ink.closePath();
    ink.fill();
    ink.stroke();

    ink.strokeStyle = "#f3e3bdba";
    ink.lineWidth = .64;
    ink.beginPath();
    ink.moveTo(-1.66, .85);
    ink.lineTo(1.61, .72);
    ink.stroke();
    ink.fillStyle = "#e4b280";
    ink.beginPath();
    ink.ellipse(0, -2.5, 1.07, 1.09, 0, 0, circle);
    ink.fill();
    ink.fillStyle = "#211d24";
    ink.beginPath();
    ink.ellipse(-.02, -3.83, 1.45, 1.3, -.09, 0, circle);
    ink.fill();
    ink.strokeStyle = "#c6b5a0";
    ink.lineWidth = .62;
    ink.stroke();

    ink.strokeStyle = "#c1aa90";
    ink.lineWidth = .64;
    ink.beginPath();
    ink.moveTo(3.25, 3.4);
    ink.lineTo(3.1, carriesFlag ? -7.7 : -5.5);
    ink.stroke();
    ink.fillStyle = carriesFlag ? color : "#cebda8";
    ink.beginPath();
    if (carriesFlag) {
      ink.moveTo(3.1, -7.7);
      ink.quadraticCurveTo(5.1, -8.5 - swing * .9, 8.7, -7.3 + swing * .8);
      ink.lineTo(7.3, -5.9 + swing * .65);
      ink.lineTo(8.7, -4.6 + swing * .65);
      ink.quadraticCurveTo(5.1, -5.5 + swing * .6, 3.1, -4);
    } else {
      ink.moveTo(3.1, -7);
      ink.lineTo(3.8, -4.8);
      ink.lineTo(2.45, -4.8);
    }
    ink.closePath();
    ink.fill();
    if (unit === "engineer") {
      ink.strokeStyle = "#614325";
      ink.lineWidth = .6;
      ink.fillStyle = "#e5b362";
      ink.fillRect(-4.2, .6, 8.4, 3.3);
      ink.strokeRect(-4.2, .6, 8.4, 3.3);
      ink.fillStyle = "#614325";
      for (const x of [-2.8, 2.1]) ink.fillRect(x, .6, .7, 3.3);
      ink.fillStyle = "#eed596";
      ink.fillRect(-3, -4.9, 6, 1.8);
    }
    return sprite;
  });
  soldierSprites.set(key, frames);
  return frames;
}

function drawSoldier(x, y, heading, scale, pace, color, carriesFlag, unit = "infantry") {
  const frames = soldierFrames(color, carriesFlag, unit);
  const frame = Math.floor(pace) % frames.length;
  context.save();
  context.translate(x, y);
  context.rotate(heading + Math.PI / 2);
  const size = 20 * scale;
  context.drawImage(frames[frame], -size / 2, -size / 2, size, size);
  context.restore();
}

function healthArc(x, y, radius, progress) {
  const start = -Math.PI / 2;
  context.beginPath();
  context.arc(x, y, radius, start, start + circle * progress);
  context.stroke();
}

function markCamp(camp, point, color, time) {
  const { x, y } = point;
  const radius = campRadius(camp);
  const selected = scene.selected === camp.id;
  if (scene.defenses) return;
  if (camp.visible !== false && camp.hp != null && (camp.faction || camp.hp < camp.max_hp)) {
    const ring = radius - .65;
    const stroke = Math.min(radius * .145, 1.7);
    context.lineWidth = stroke + 1.2;
    context.strokeStyle = camp.hp < camp.max_hp ? "#211b1a" : "#3c3431";
    healthArc(x, y, ring, 1);
    context.lineWidth = stroke;
    context.strokeStyle = color;
    healthArc(x, y, ring, Math.min(1, camp.hp / camp.max_hp));
    if (camp.hp > camp.max_hp && camp.upgrade_at_hp > camp.max_hp) {
      context.strokeStyle = "#ffda8d";
      context.lineWidth = stroke;
      healthArc(x, y, radius + 1.4, (camp.hp - camp.max_hp) / (camp.upgrade_at_hp - camp.max_hp));
    }
  }
  if (selected || scene.focus && scene.focus === camp.faction) {
    context.lineWidth = (selected ? 1.8 : 1) / Math.sqrt(mapZoom());
    context.strokeStyle = color + (selected ? "dd" : "88");
    soilRing(x, y, Math.max(10, radius * (camp.faction ? 2.18 : 1.42)), camp.x / 40 + time * .48);
  }
  if (camp.visible !== false && camp.soldiers) drawPatrol(camp, point, color, time);
}

// New recruits join the end of a column. Its head keeps moving when troops depart.
function drawPatrol(camp, point, color, time) {
  const radius = campRadius(camp);
  const limit = Math.min(12, Math.max(6, Math.floor(radius)));
  const soldiers = Math.min(camp.soldiers, 2 * limit);
  for (let index = 0; index < soldiers; index++) {
    const outer = index >= limit;
    const position = index % limit;
    const pace = time * (outer ? 8 : 10) + index * 1.8 + camp.x;
    const orbit = radius * (outer ? 1.82 : 1.37) + 2 + Math.sin(pace * .33) * .42;
    const direction = outer ? -1 : 1;
    const step = circle / (outer ? limit + 3 : limit);
    const angle = camp.x * .031 + camp.y * .007 + direction * (time * (outer ? .49 : .67) - position * step)
      + (outer ? 1.2 : 0);
    const squash = .86;
    const x = point.x + Math.cos(angle) * orbit;
    const y = point.y + Math.sin(angle) * orbit * squash;
    const heading = Math.atan2(direction * Math.cos(angle) * squash, -direction * Math.sin(angle));
    drawSoldier(x, y, heading, Math.max(.33, radius / 23), pace, color, position === 0 && soldiers >= 4);
  }
}

const unitMark = { infantry: "步", cavalry: "骑", engineer: "工" };
const distance = (a, b) => Math.hypot(a.x - b.x, a.y - b.y);

function lineLength(path) {
  let length = 0;
  for (let i = 1; i < path.length; i++) length += distance(path[i - 1], path[i]);
  return length;
}

// Walk a polyline by distance. Skip repeated points (e.g. when building a bridge).
function along(path, offset) {
  for (let i = 1; i < path.length; i++) {
    const a = path[i - 1], b = path[i];
    const length = distance(a, b);
    if (length && (offset <= length || i === path.length - 1)) {
      const dx = b.x - a.x, dy = b.y - a.y;
      return { x: a.x + dx * offset / length, y: a.y + dy * offset / length,
        direction: Math.atan2(dy, dx), index: i };
    }
    offset -= length;
  }
  const { x, y } = path.at(-1);
  return { x, y, index: path.length };
}

function positionAt(march, fraction) {
  const { incoming, history, future } = march;
  if (!march.travel || fraction >= 1) {
    return { ahead: [incoming.at(-1), ...future], behind: [...incoming].reverse().concat(history) };
  }
  const front = along(incoming, march.travel * fraction);
  const ahead = [front, ...incoming.slice(front.index), ...future];
  const behind = [front, ...incoming.slice(0, front.index).reverse(), ...history];
  return { ahead, behind };
}

// Interpolate the lead soldier along the bends that disappeared from the last
// snapshot. Keep a short trail so the rear ranks turn at the same landmarks.
function groupMarches(next, previous, fraction, sameTick) {
  const groups = new Map();
  for (const march of next.snapshot.marches) {
    const key = [march.faction, march.unit, march.from, march.to, march.forest, march.ford,
      march.building, march.x, march.y].join("/");
    const group = groups.get(key);
    if (group) {
      group.count += march.count;
      group.ids.push(march.id);
      continue;
    }
    const destination = next.camps.get(march.to);
    const future = march.path?.slice(1) ?? (destination ? [destination] : []);
    const old = previous.get(march.id);
    const point = { x: march.x, y: march.y };
    let incoming = [point], history = [];
    if (old && sameTick) {
      incoming = old.incoming;
      history = old.history;
    } else if (old) {
      const { ahead, behind } = positionAt(old, fraction);
      // A redacted route contains only the current position.
      const passed = future.length ? Math.max(1, ahead.length - future.length) : 1;
      incoming = [...ahead.slice(0, passed), point];
      history = behind.slice(1).filter((p, i) => distance(p, behind[i]) > .01).slice(0, 12);
    }
    groups.set(key, { ...march, ids: [march.id], incoming, history, future, travel: lineLength(incoming) });
  }
  return [...groups.values()];
}

// Reserve the actual labels after the spectator page has laid them out. A
// compact map hides most neutral names; avoid blocking empty ground there.
function measureCampLabels() {
  const fieldRect = world.getBoundingClientRect();
  const zoom = mapZoom();
  const boxes = [];
  for (const el of layer.querySelectorAll(".camp-label")) {
    if (getComputedStyle(el).visibility === "hidden") continue;
    const rect = el.getBoundingClientRect();
    if (rect.width && rect.height) boxes.push({
      x: (rect.x - fieldRect.x + rect.width / 2) / zoom, y: (rect.y - fieldRect.y + rect.height / 2) / zoom,
      w: (rect.width / 2 + 1) / zoom, h: (rect.height / 2 + 1) / zoom,
    });
  }
  return boxes;
}

function label(text, point, color, occupied, style = "march") {
  const solid = style === "ambush" || style === "banner";
  const preferred = style === "inspect";
  const { small, width, height } = geometry;
  const zoom = mapZoom();
  context.font = "600 " + ((small ? 11 : 13) / zoom) + "px system-ui, sans-serif";
  const half = context.measureText(text).width / 2 + (small ? 3 : 5) / zoom;
  const gap = (small ? 10 : 14) + 8 / zoom;
  // Keep the text alongside a column, leaving its route and arrowheads visible.
  const sides = [[gap + half, 0], [-gap - half, 0]];
  const above = [[0, -gap], [0, gap], [0, -1.45 * gap], [0, 1.45 * gap]];
  const offsets = Math.abs(Math.sin(point.heading ?? 0)) > .7 ? sides.concat(above) : above.concat(sides);
  offsets.push([gap, -gap], [-gap, -gap], [gap, gap], [-gap, gap]);
  if (solid || style === "impact") offsets.unshift([0, 0], [-gap, 0], [gap, 0], [-2 * gap, 0], [2 * gap, 0]);
  const fallback = [0, solid ? 0 : -gap];
  if (preferred || style === "ambush") offsets.push(fallback);
  for (const location of offsets) {
    const [dx, dy] = location;
    const x = point.x + dx, y = point.y + dy;
    const px = x * zoom + panX, py = y * zoom + panY;
    if (px < half * zoom || px > width - half * zoom || py < 11 || py > height - 11) continue;
    if (location !== fallback && occupied.some(r => Math.abs(x - r.x) < r.w + half
      && Math.abs(y - r.y) < r.h + (small ? 7 : 9) / zoom)) continue;
    context.textAlign = "center";
    context.strokeStyle = "#2d2726";
    if (solid || preferred) {
      context.fillStyle = color;
      context.lineWidth = 1.5 / zoom;
      context.beginPath();
      context.roundRect(x - half, y - 9 / zoom, half * 2, 18 / zoom, 3 / zoom);
      context.fill();
      context.stroke();
      context.fillStyle = "#1e1918";
    } else {
      context.lineWidth = 4 / zoom;
      context.strokeText(text, x, y + 4 / zoom);
      context.fillStyle = color;
    }
    context.fillText(text, x, y + 4 / zoom);
    occupied.push({ x, y, w: half, h: 10 / zoom });
    return;
  }
}

function highlight({ x, y }, color, time) {
  const radius = geometry.radius * (1.6 + .12 * Math.cos(time * 3));
  context.lineWidth = 4.5;
  context.strokeStyle = "#211e1b";
  soilRing(x, y, radius, time);
  context.lineWidth = 2.5;
  context.strokeStyle = color;
  soilRing(x, y, radius, time);
}

function route(path, color, time, inspect, destination) {
  const length = lineLength(path);
  const radius = destination ? campRadius(destination) : 5;
  const stop = length - radius - 3;
  if (stop <= 0) return;
  // Grow the strokes more slowly than the map so converging routes still
  // leave individual troops and the defenders' health arc readable.
  const weight = 1 / Math.sqrt(mapZoom());
  const width = (geometry.small ? 1.4 : 2.1) * weight;
  const arrow = (geometry.small ? 2.8 : 4) * weight;
  context.save();
  context.lineCap = context.lineJoin = "round";
  context.beginPath();
  const edge = along(path, stop);
  for (let i = 0; i < edge.index; i++) context.lineTo(path[i].x, path[i].y);
  context.lineTo(edge.x, edge.y);
  // Anchor arrowheads to the destination so bends stay stable as troops advance.
  for (let d = stop - 5; d > 15; d -= (geometry.small ? 57 : 84) * weight) {
    const tip = along(path, d);
    const dx = Math.cos(tip.direction) * arrow, dy = Math.sin(tip.direction) * arrow;
    context.moveTo(tip.x - dx - dy, tip.y - dy + dx);
    context.lineTo(tip.x, tip.y);
    context.lineTo(tip.x - dx + dy, tip.y - dy - dx);
  }
  context.lineWidth = width + (inspect ? 4 : 2.5) * weight;
  context.strokeStyle = "#302826dc";
  context.stroke();
  context.lineWidth = width + (inspect ? 1.2 * weight : 0);
  context.strokeStyle = color;
  context.stroke();
  if (length > radius * 2) {
    const end = path.at(-1);
    context.setLineDash([4 * weight, 5 * weight]);
    context.lineDashOffset = -(time * 10 % 9) * weight;
    context.lineWidth = (inspect ? 2.2 : 1.5) * weight;
    context.beginPath();
    context.arc(end.x, end.y, radius + 3, 0, circle);
    context.stroke();
  }
  context.restore();
}

function markMarch(march, path, time, occupied) {
  const faction = scene.factions.get(march.faction);
  const color = colorOf(faction);
  const inspect = march.ids.includes(scene.inspectMarch);
  const { small } = geometry;
  const { ahead } = path;
  const behind = path.behind.map(project);
  const front = ahead[0];
  if (inspect) highlight(front, color, time);
  if (scene.defenses && !inspect) {
    context.beginPath();
    context.fillStyle = color;
    context.arc(front.x, front.y, small ? 3 : 4, 0, circle);
    context.fill();
    return;
  }
  const direction = along(ahead, 0).direction ?? (along(behind, 0).direction ?? Math.PI) + Math.PI;
  const unit = march.unit ?? "infantry";
  const mounted = unit === "cavalry";
  const count = Math.min(march.count, small ? 6 : mounted ? 7 : 9);
  const columns = unit === "engineer" || count < 5 ? 2 : 3;
  const stride = (small ? 6 : 9) * (mounted ? 1.5 : 1);
  const haste = scene.snapshot.tactics?.effects?.some(e => e.kind === "haste" && march.ids.includes(e.march));
  const pace = march.building ? 0 : time * (mounted ? 18 : unit === "engineer" ? 10 : 12) * (haste ? 1.8 : 1);
  if (haste) {
    context.save();
    context.translate(front.x, front.y);
    context.rotate(direction);
    context.lineJoin = "round";
    context.beginPath();
    for (const offset of [1, 5]) {
      const x = offset + stride + Math.sin(time * 7);
      context.moveTo(x, -4);
      context.lineTo(x + 3, 0);
      context.lineTo(x, 4);
    }
    context.lineWidth = 3;
    context.strokeStyle = "#3d271b";
    context.stroke();
    context.lineWidth = 1.6;
    context.strokeStyle = "#ffdb81";
    context.stroke();
    context.restore();
  }
  for (let i = count - 1; i >= 0; i--) {
    const row = Math.floor(i / columns);
    const rowSize = Math.min(columns, count - row * columns);
    const lane = i % columns - (rowSize - 1) / 2;
    const depth = (row + Math.abs(lane) * (mounted ? .63 : .22)) * stride;
    const side = lane * (small ? 5 : 7);
    const past = along(behind, depth);
    const angle = past.direction != null && depth > 0 ? past.direction + Math.PI : direction;
    const x = (past.direction != null ? past.x : front.x - Math.cos(angle) * depth) + Math.sin(angle) * side;
    const y = (past.direction != null ? past.y : front.y - Math.sin(angle) * depth) - Math.cos(angle) * side;
    drawSoldier(x, y, angle, small ? .61 : .86, pace + i * 1.34, color, i === 0, unit);
    occupied.push({ x, y, w: small ? 3 : 4, h: small ? 3 : 4 });
  }
  const title = (small ? "" : faction?.mark ?? "") + (march.building ? "架桥" : unitMark[unit])
    + (small ? "" : " ") + numbers.format(march.count);
  return { title, front: { ...front, heading: direction }, color: path.ink, inspect, opacity: context.globalAlpha };
}

function markAmbushes(snapshot, time, occupied) {
  const selected = scene.inspectAmbush;
  for (const group of snapshot.ambushes ?? []) {
    const color = colorOf(scene.factions.get(group.faction));
    const inspect = selected?.faction === group.faction && selected.forest === group.forest;
    const point = project(group);
    context.globalAlpha = scene.focus && group.faction !== scene.focus ? .32 : 1;
    if (inspect) highlight(point, color, time);
    label("伏 " + numbers.format(group.count), point, color, occupied, "ambush");
  }
  context.globalAlpha = 1;
  for (const pontoon of snapshot.pontoons ?? []) {
    const ford = snapshot.terrain?.fords[pontoon.ford];
    if (!ford) continue;
    const seconds = Math.ceil((pontoon.expires_tick - snapshot.tick) * snapshot.tick_ms / 1000);
    if (seconds < 1) continue;
    const midpoint = project({ x: (ford.a.x + ford.b.x) / 2, y: (ford.a.y + ford.b.y) / 2 });
    label("浮 " + seconds + "秒", midpoint, "#f3d796", occupied);
  }
}

// Compare consecutive server views only. A disappearing unit may simply have
// left sight; never infer losses from its absence or from a hidden camp.
function trackImpacts(next) {
  const { snapshot, factions } = next;
  const events = snapshot.tick === scene.snapshot.tick ? [] :
    (snapshot.events ?? []).filter(e => e.tick === snapshot.tick);
  const signal = (id, point, text, color, banner = false) =>
    impacts.set(id, { point, text, color, banner, start: visualTime });
  if (snapshot.view) {
    for (const [id, hit] of impacts) {
      if (!snapshot.vision?.some(v => distance(v, hit.point) <= v.radius)) impacts.delete(id);
    }
  }
  for (const camp of snapshot.camps) {
    const old = scene.camps.get(camp.id);
    if (!old?.visible || !camp.visible) {
      impacts.delete(camp.id);
      continue;
    }
    if (old.faction !== camp.faction && camp.faction) {
      const side = factions.get(camp.faction);
      signal(camp.id, camp, side.mark + "军占领", colorOf(side), true);
    } else if (camp.level > old.level) {
      signal(camp.id, camp, "升至" + camp.level + "级", "#ffda8d", true);
    } else if (old.hp > camp.hp) {
      signal(camp.id, camp, "−" + (old.hp - camp.hp) + " 血", "#ff9a7a");
    } else if (events.some(e => e.kind === "attack" && e.camp === camp.id)) {
      signal(camp.id, camp, "交战", "#ffba8f");
    }
  }
  if (!events.some(e => e.kind === "clash" || e.kind === "ambush")) return;
  const prior = new Map(scene.snapshot.marches.map(m => [m.id, m]));
  for (const march of snapshot.marches) {
    const old = prior.get(march.id);
    if (old && !old.building && old.count > march.count) {
      signal("m" + march.id, march, "−" + (old.count - march.count) + " 兵", "#ff9a7a");
    }
  }
  for (const a of snapshot.ambushes ?? []) {
    const old = scene.snapshot.ambushes?.find(p => p.forest === a.forest && p.faction === a.faction);
    if (old && old.count > a.count) signal("a" + a.forest, a, "伏击", "#ffba8f");
  }
}

function paintImpacts(occupied) {
  for (const [id, hit] of impacts) {
    const age = (visualTime - hit.start) / (hit.banner ? 1050 : 850);
    if (age >= 1) {
      impacts.delete(id);
      continue;
    }
    const { x, y } = project(hit.point);
    const camp = scene.camps.get(id);
    const size = camp ? campRadius(camp) : geometry.radius * .65;
    const pulse = 1 - (1 - age) ** 3;
    context.globalAlpha = .9 * (1 - age);
    context.strokeStyle = hit.color;
    context.lineWidth = 3.5 - 2.5 * age;
    soilRing(x, y, size * (1 + 1.55 * pulse), hit.point.x);
    context.globalAlpha = Math.min(1, (1 - age) * 3.5);
    const orbit = geometry.small ? 1.45 : 1.9;
    const lift = size * (camp?.soldiers ? orbit : 1.2) + 10;
    const text = geometry.small ? hit.text.replace("军占领", "占领").replace(" ", "") : hit.text;
    label(text, { x, y: y - lift }, hit.color, occupied, hit.banner ? "banner" : "impact");
  }
  context.globalAlpha = 1;
}

function requestPaint() {
  if (!document.hidden && !animation) animation = requestAnimationFrame(paint);
}

function progress() {
  if (!motion || reducedMotion.matches) return 1;
  return Math.min(1, (visualTime - motion.started) / motion.duration);
}

function paint(now) {
  animation = 0;
  if (!geometry || !scene?.snapshot) return;
  const { snapshot, factions, camps, focus, selected } = scene;
  const animate = running && !reducedMotion.matches && !document.hidden;
  if (animate && lastFrame !== null) visualTime += Math.min(now - lastFrame, 60);
  lastFrame = animate ? now : null;
  const time = visualTime / 1000;
  const { ratio } = geometry;
  const scale = ratio * mapZoom();
  context.resetTransform();
  context.clearRect(0, 0, canvas.width, canvas.height);
  context.setTransform(scale, 0, 0, scale, panX * ratio, panY * ratio);
  const labelSpace = impacts.size || formations.length || snapshot.ambushes?.length || snapshot.pontoons?.length;
  if (labelSpace && !campLabels) campLabels = measureCampLabels();
  const occupied = labelSpace ? campLabels.slice() : [];
  const fraction = progress();
  // Lay the routes under every garrison and troop, including crossing columns.
  const paths = formations.map(march => {
    const path = positionAt(march, fraction);
    path.ahead = path.ahead.map(project);
    path.ink = "color-mix(in srgb, " + colorOf(factions.get(march.faction)) + " 64%, #f4eeff)";
    path.opacity = !focus || march.faction === focus ? 1 : camps.get(march.to)?.faction === focus ? .86 : .2;
    context.globalAlpha = path.opacity;
    route(path.ahead, path.ink, time, march.ids.includes(scene.inspectMarch), camps.get(march.to));
    return path;
  });
  for (const camp of snapshot.camps) {
    const point = project(camp);
    if (labelSpace) {
      const extent = campRadius(camp) * (camp.faction && camp.soldiers ? 1.9 : 1);
      occupied.push({ ...point, w: extent, h: extent });
    }
    context.globalAlpha = focus && camp.faction !== focus && camp.id !== selected ? .26 : 1;
    markCamp(camp, point, colorOf(factions.get(camp.faction)), time);
  }
  const captions = [];
  for (const [i, march] of formations.entries()) {
    context.globalAlpha = paths[i].opacity;
    const caption = markMarch(march, paths[i], time, occupied);
    if (caption) captions.push(caption);
  }
  paintImpacts(occupied);
  for (const { title, front, color, inspect, opacity } of captions) {
    context.globalAlpha = opacity;
    label(title, front, color, occupied, inspect ? "inspect" : "march");
  }
  markAmbushes(snapshot, time, occupied);
  if (animate && (formations.length || impacts.size || scene.inspectAmbush || (!scene.defenses && snapshot.camps.some(c => c.soldiers)))) {
    requestPaint();
  } else {
    lastFrame = null;
  }
}

export function setRunning(value) {
  running = value;
  if (!running) {
    lastFrame = null;
    cancelAnimationFrame(animation);
    animation = 0;
  }
  requestPaint();
}

export function draw(next, reset) {
  campLabels = null;
  const previous = scene?.snapshot;
  if (previous !== next.snapshot || reset) {
    updateBackdrop(next.snapshot);
    const jump = !previous || !running || reset || document.hidden || reducedMotion.matches
      || next.snapshot.phase !== "running" || previous.match_id !== next.snapshot.match_id
      || next.snapshot.view !== previous.view || next.snapshot.tick < previous.tick
      || next.snapshot.tick > previous.tick + 1;
    const prior = new Map();
    if (!jump) for (const group of formations) for (const id of group.ids) prior.set(id, group);
    const sameTick = previous?.tick === next.snapshot.tick;
    formations = groupMarches(next, prior, progress(), sameTick);
    if (jump) {
      motion = null;
      impacts.clear();
    } else {
      if (!sameTick) motion = { started: visualTime, duration: next.snapshot.tick_ms };
      trackImpacts(next);
    }
  }
  scene = next;
  requestPaint();
}

document.addEventListener("visibilitychange", () => {
  lastFrame = null;
  motion = null;
  impacts.clear();
  requestPaint();
});
reducedMotion.addEventListener("change", () => {
  motion = null;
  impacts.clear();
  requestPaint();
});
new ResizeObserver(measure).observe(field);
