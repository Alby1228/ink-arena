import { initMapScale, focusMapPin, focusMapArmy, resetMapScale, mapZoom, renderFort } from "./map-scale.js";
import { renderCards } from "./cards.js";
import { colorOf, draw, setRunning } from "./battlefield.js";

const el = Object.fromEntries([...document.querySelectorAll("[id]")].map(element => [element.id, element]));
const numbers = new Intl.NumberFormat("zh-CN");
const critical = new Set(["capture", "supply", "eliminated", "win", "card"]);
const units = { infantry: "步兵", cavalry: "轻骑", engineer: "工兵" };
const supply = { name: "粮道", mark: "道", effect: "守住任一粮道营即可为本军皇城供粮。两路全断时，守城计时暂停。" };
const specials = {
  capital: { name: "皇城", mark: "皇", effect: "" },
  granary: { name: "粮仓", mark: "粮", effect: "全军营地的产兵速度提高 10%。" },
  stable: { name: "马场", mark: "马", effect: "全军新出发的部队行军速度提高 20%。" },
  fortress: { name: "要塞", mark: "塞", effect: "有主后每 3 秒恢复 1 血，至本级满血为止，不会自动升级。" },
  watchtower: { name: "瞭望塔", mark: "瞭", effect: "发现半径 600 内的伏兵，预警前往此范围的敌军并显示抵达时间。" },
};
const victory = { capital: "守城获胜", elimination: "全歼获胜" };
const pins = new Map();
const roster = new Map();
const view = {
  snapshot: null, camps: new Map(), factions: new Map(),
  selected: null, focus: null, defenses: false, inspectMarch: null, inspectAmbush: null,
};
let stream;
let paused = false;
let keyOnly = false;
let armiesOpen = false;
let logVersion = "";
let previousOwnership = "";

function node(tag, className, value) {
  const element = document.createElement(tag);
  if (className) element.className = className;
  if (value !== undefined) element.textContent = value;
  return element;
}

function icon(id) {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  const use = document.createElementNS(svg.namespaceURI, "use");
  svg.classList.add("icon");
  svg.setAttribute("aria-hidden", "true");
  use.setAttribute("href", "#" + id);
  svg.append(use);
  return svg;
}

function text(target, value) {
  if (target.textContent !== String(value)) target.textContent = value;
}

function clock(tick, tickMs) {
  const total = Math.floor(tick * tickMs / 1000);
  const minutes = String(Math.floor(total / 60)).padStart(2, "0"); // taste-skill-ignore: clock
  return minutes + ":" + String(total % 60).padStart(2, "0"); // taste-skill-ignore: clock
}

function status(message, state) {
  text(el.phase, message);
  el.connection.dataset.state = state;
}

function renderStatus(snapshot) {
  const winner = view.factions.get(snapshot.winner);
  const phase = {
    waiting: "等待开战",
    running: "对战中",
    finished: winner ? winner.name + "获胜" : "平局",
  };
  el.connection.dataset.phase = snapshot.phase;
  status(phase[snapshot.phase], "live");
  text(el.elapsed, clock(snapshot.tick, snapshot.tick_ms));
  const restricted = snapshot.view === "public";
  el["army-totals"].hidden = restricted;
  el["army-events"].hidden = restricted;
  el["public-note"].hidden = !restricted;
  text(el.marches, restricted ? "—" : snapshot.marches.length);
  text(el.ambushes, restricted ? "—" : (snapshot.ambushes ?? []).length);
  el["see-armies"].disabled = snapshot.phase === "waiting";
  el["view-as"].disabled = restricted;
  const owned = snapshot.camps.filter(camp => camp.faction).length;
  text(el.owned, owned);
  text(el.neutral, snapshot.camps.length - owned);
  el.pause.disabled = false;
  el.pause.hidden = snapshot.phase === "finished";
}

function capitalSeconds({ capital, tick_ms }) {
  return capital.required_ticks * tick_ms / 1000;
}

function renderCapital(snapshot) {
  const { capital, tick_ms, phase, victory_reason, winner } = snapshot;
  const button = el["capital-watch"];
  const camp = view.camps.get(capital?.camp);
  const holder = view.factions.get(capital?.faction);
  const cut = Boolean(holder && !capital.supplied && phase !== "finished");
  const chapter = phase === "finished" ? "战局已定" : phase === "waiting" ? "诸军列阵"
    : cut ? "断粮之围" : holder ? "皇城攻守" : "群雄逐鹿";
  text(el["map-title"], snapshot.map.name + " · " + chapter);
  button.hidden = !camp || (phase === "finished" && victory_reason !== "capital");
  el["supply-routes"].hidden = button.hidden || !capital?.supply_camps?.length;
  if (button.hidden) return;

  const duration = capitalSeconds(snapshot);
  const elapsed = Math.floor(capital.held_ticks * tick_ms / 1000);
  const remaining = duration - elapsed;
  let message = "占领皇城并保有粮道";
  if (holder) message = cut ? "粮道中断，暂停计时" : "再守 " + remaining + " 秒即胜";
  if (phase === "finished" && winner) message = view.factions.get(winner).name + victory.capital;
  text(el["capital-name"], "皇城 · " + camp.name);
  text(el["capital-holder"], holder ? holder.name + "守城" : "皇城无主");
  text(el["held-time"], elapsed);
  text(el["required-time"], " / " + duration + " 秒");
  text(el["capital-state"], message);
  button.style.setProperty("--side", colorOf(holder));
  button.style.setProperty("--held", Math.min(1, capital.held_ticks / capital.required_ticks) * 100 + "%");
  button.dataset.urgent = Boolean(holder && !cut && remaining <= 10);
  button.dataset.cut = cut;
  button.dataset.owned = Boolean(holder);
  button.title = "定位" + camp.name + "，" + specials.capital.effect;
  for (const link of el["supply-links"].children) {
    const route = view.camps.get(link.dataset.id);
    const side = view.factions.get(route.faction);
    link.style.setProperty("--side", colorOf(side));
    link.dataset.active = Boolean(side && side === holder);
    text(link.querySelector("strong"), side?.name ?? "无主");
  }
}

function weak(camp) {
  return camp.visible !== false && Boolean(camp.faction) && camp.hp + camp.soldiers <= 5;
}

function newRow(faction) {
  const row = node("tr");
  row.style.setProperty("--side", colorOf(faction));
  const button = node("button", "faction-name");
  const seal = node("span", "faction-seal", faction.mark);
  seal.setAttribute("aria-hidden", "true");
  const name = node("span");
  const remark = node("span", "faction-state");
  name.append(node("strong", "", faction.name), remark);
  button.append(seal, name);
  button.addEventListener("click", () => {
    view.focus = view.focus === faction.id ? null : faction.id;
    selectCamp(null);
    if (view.focus) {
      resetMapScale();
      bringMapIntoView();
    }
  });
  const label = node("td");
  label.append(button);
  const stats = Array.from({ length: 4 }, () => node("td"));
  row.append(label, ...stats);
  el["faction-rows"].append(row);
  const entry = { row, stats, button, remark };
  roster.set(faction.id, entry);
  return entry;
}

function renderFactions(snapshot) {
  const { factions, camps, marches, phase, winner } = snapshot;
  const ownership = [];
  const visibleStrength = [];
  for (const side of factions) {
    const { row, button, stats, remark } = roster.get(side.id) ?? newRow(side);
    const held = camps.filter(c => c.faction === side.id);
    const count = (sum, group) => sum + (group.faction === side.id ? group.count : 0);
    const away = marches.reduce(count, 0);
    const reserve = (snapshot.ambushes ?? []).reduce(count, 0);
    const total = held.reduce((sum, c) => sum + c.soldiers, away + reserve);
    const values = snapshot.view && snapshot.view !== side.id
      ? [held.length, null, null, null]
      : [held.length, total, away, held.filter(weak).length];
    for (const [i, value] of values.entries()) {
      text(stats[i], value == null ? "—" : numbers.format(value));
      stats[i].classList.toggle("zero", !value);
      stats[i].classList.toggle("weak", i === 3 && value > 0);
    }
    if (values[1] !== null) visibleStrength.push([row, total]);
    else row.style.removeProperty("--strength");
    const owned = (side.specials ?? []).map(type => specials[type]).filter(Boolean);
    let description = owned.map(special => special.name).join(" ");
    if (description.length > 6) description = owned.map(special => special.mark).join(" ");
    if (!side.alive) description = "已出局";
    else if (winner === side.id) description = victory[snapshot.victory_reason] ?? "获胜";
    else if (phase === "waiting") description = side.ready ? "已就绪" : "待接入";
    text(remark, description);
    button.title = ["聚焦" + side.name + "的营地与行军", ...owned.map(special =>
      special.name + " · " + special.effect)].join("\n");
    row.classList.toggle("faction-eliminated", !side.alive);
    button.disabled = !side.alive;
    for (let i = 0; i < held.length; i++) ownership.push(side.id);
  }
  const largest = Math.max(1, ...visibleStrength.map(([, n]) => n));
  for (const [row, n] of visibleStrength) {
    row.style.setProperty("--strength", 100 * n / largest + "%");
  }
  const regions = ownership.join();
  if (regions !== previousOwnership) {
    el.territory.replaceChildren(...camps.map((_, i) => {
      const mark = node("span");
      const faction = view.factions.get(ownership[i]);
      if (faction) mark.style.setProperty("--side", colorOf(faction));
      return mark;
    }));
    previousOwnership = regions;
  }
  const ready = factions.filter(faction => faction.ready).length;
  const alive = factions.filter(faction => faction.alive).length;
  text(el["faction-count"], phase === "waiting"
    ? ready + " / " + factions.length + " 已就绪" : alive + " / " + factions.length + " 在场");
  el["faction-empty"].hidden = true;
}

function bringMapIntoView() {
  const map = el["atlas-field"];
  if (map.getBoundingClientRect().top < 0) map.scrollIntoView({ block: "start" });
}

function locate(id) {
  if (!view.camps.has(id)) return;
  selectCamp(id);
  focusMapPin(pins.get(id).button);
  bringMapIntoView();
  pins.get(id).button.focus({ preventScroll: true });
}

function openingLine(faction) {
  const camp = view.snapshot.camps.find(site => site.faction === faction.id);
  const item = node("li", "opening");
  const button = node("button");
  button.style.setProperty("--side", colorOf(faction));
  button.append(node("strong", "", faction.name), "驻守" + camp.name,
    node("span", "meta", camp.level + " 级" + (camp.visible === false ? "" : " · " + camp.soldiers + " 兵")), icon("inspect"));
  button.addEventListener("click", () => locate(camp.id));
  item.append(button);
  return item;
}

function eventLine(event) {
  const item = node("li");
  const faction = view.factions.get(event.faction);
  const target = view.camps.get(event.camp);
  item.dataset.eventId = event.id;
  item.dataset.emphasis = critical.has(event.kind);
  if (faction) item.style.setProperty("--side", colorOf(faction));
  const message = node(target ? "button" : "span", "event-message");
  if (faction) {
    const body = event.message.startsWith(faction.name) ? event.message.slice(faction.name.length) : " " + event.message;
    message.append(node("strong", "", faction.name), body);
  } else {
    message.textContent = event.message;
  }
  if (target) {
    message.append(icon("inspect"));
    message.title = "定位" + target.name;
    message.addEventListener("click", () => locate(target.id));
  }
  item.append(node("time", "event-time", clock(event.tick, view.snapshot.tick_ms)), message);
  return item;
}

function armyName(group) {
  const type = units[group.unit] ?? (group.forest != null ? "伏兵" : "步兵");
  return view.factions.get(group.faction).name + type + " " + group.count;
}

function renderArmies() {
  const { marches, ambushes = [], pontoons = [], tick, tick_ms } = view.snapshot;
  const list = el.armies;
  const active = new Set();
  const previous = new Map([...list.children].map(item => [item.dataset.key, item]));
  // Reuse moving rows to preserve focus, scroll position and pointer clicks during live updates.
  function entry(key, group, title, path, inspect) {
    active.add(key);
    let item = previous.get(key);
    if (!item) {
      item = node("li");
      item.dataset.key = key;
      const line = node(inspect ? "button" : "div");
      line.append(node("strong"), node("span"));
      if (inspect) {
        line.append(icon("inspect"));
        line.addEventListener("click", () => {
          view.focus = null;
          view.selected = view.inspectMarch = view.inspectAmbush = null;
          inspect();
          renderSelection();
          draw({ ...view });
          bringMapIntoView();
        });
      }
      item.append(line);
      list.append(item);
    }
    item.style.setProperty("--side", colorOf(view.factions.get(group.faction)));
    text(item.querySelector("strong"), title);
    text(item.querySelector("span"), path);
  }
  for (const m of marches) {
    const obscured = view.snapshot.view && view.snapshot.view !== m.faction;
    const from = view.camps.get(m.from)?.name ?? (obscured ? "未知" : "林中");
    const to = view.camps.get(m.to)?.name ?? (m.forest == null ? "未知" : "林 " + m.forest + " 设伏");
    const via = m.building ? "架桥中" : m.ford != null ? "浅滩 " + m.ford : "";
    entry("m" + m.id, m, armyName(m), [from, via, to].filter(Boolean).join(" → "),
      () => { view.inspectMarch = m.id; });
  }
  for (const a of ambushes) {
    entry("a" + a.faction + "/" + a.forest, a, armyName(a),
      "林 " + a.forest + " 待命", () => { view.inspectAmbush = { faction: a.faction, forest: a.forest }; });
  }
  for (const p of pontoons) {
    const remaining = Math.max(0, Math.ceil((p.expires_tick - tick) * tick_ms / 1000));
    entry("p" + p.ford, p, "浅滩 " + p.ford + " 浮桥", "各军可过 · 余 " + remaining + " 秒");
  }
  for (const [key, item] of previous) if (!active.has(key)) item.remove();
  el["event-empty"].hidden = active.size > 0;
  if (!active.size) text(el["event-empty"], "当前视角下暂无行军、伏兵或浮桥");
}

function renderLog() {
  const { snapshot } = view;
  if (!snapshot) return;
  const { events, phase, factions } = snapshot;
  if (armiesOpen) {
    renderArmies();
    return;
  }
  const version = [phase, events[0]?.id, events.at(-1)?.id, keyOnly].join("/");
  if (version === logVersion) return;
  logVersion = version;
  const list = el.events;
  const waiting = phase === "waiting";
  el.filters.hidden = waiting;
  el["deployment-note"].hidden = !waiting;
  text(el["events-title"], waiting ? "开局部署" : "战场纪事");
  list.parentElement.dataset.populated = !waiting && events.length > 0;
  if (waiting) {
    const home = snapshot.camps.find(camp => camp.faction);
    const neutrals = snapshot.camps.filter(camp => !camp.faction);
    const rate = snapshot.levels.find(level => level.level === home.level).soldiers_per_second;
    const easy = neutrals.filter(camp => camp.level === 1);
    let note = "主营每秒招募 " + rate + " 兵。";
    if (snapshot.capital) note += "无主营地随机为 1 至 5 级。";
    if (easy.length) note += "本局有 " + easy.length + " 座 1 级营地，各需 " + easy[0].max_hp + " 兵攻下。";
    text(el["deployment-note"], note);
    list.replaceChildren(...factions.map(openingLine));
    el["event-empty"].hidden = true;
    return;
  }
  if (list.firstElementChild?.classList.contains("opening")) list.replaceChildren();
  const entries = events.filter(event => !keyOnly || critical.has(event.kind));
  el["event-empty"].hidden = entries.length > 0;
  if (!entries.length) text(el["event-empty"], keyOnly ? "近期暂无关键战报" : "当前视角下暂无战报");
  // Keep the same visible line while a reader scrolls back through the live feed.
  const retained = new Set(entries.map(event => String(event.id)));
  const anchor = list.scrollTop > 0 && [...list.children].find(item =>
    retained.has(item.dataset.eventId) && item.getBoundingClientRect().bottom > list.getBoundingClientRect().top);
  const top = anchor && anchor.getBoundingClientRect().top;
  const previous = new Map([...list.children].map(item => [item.dataset.eventId, item]));
  for (const [id, item] of previous) if (!retained.has(id)) item.remove();
  for (const event of entries) {
    if (!previous.has(String(event.id))) list.prepend(eventLine(event));
  }
  if (anchor) list.scrollTop += anchor.getBoundingClientRect().top - top;
  else list.scrollTop = 0;
}

function resetLog(active = false, armies = false) {
  keyOnly = active;
  armiesOpen = armies;
  el.armies.hidden = !armies;
  el.events.hidden = armies;
  el["all-events"].setAttribute("aria-pressed", String(!active && !armies));
  el["key-events"].setAttribute("aria-pressed", String(active));
  el["army-events"].setAttribute("aria-pressed", String(armies));
  el.events.replaceChildren();
  el.armies.replaceChildren();
  logVersion = "";
}

function filterLog(active, armies = false) {
  resetLog(active, armies);
  renderLog();
}

function metric(symbol) {
  const group = node("span");
  const count = node("span");
  group.append(icon(symbol), count);
  return { group, count };
}

// Keep camp coordinates exact. Only shift overlapping captions, or the cards on the defense map.
function layoutPins() {
  for (const { button, label } of pins.values()) {
    button.style.translate = label.style.translate = "";
  }
  const field = el["map-world"].getBoundingClientRect();
  const boxes = [];
  for (const { button, label, mark, rank } of pins.values()) {
    const target = view.defenses ? button : label;
    const rect = target.getBoundingClientRect();
    const level = rank.getBoundingClientRect();
    if (!view.defenses) {
      const stamp = mark.getBoundingClientRect();
      boxes.push({ left: stamp.left, top: level.top, right: level.right, bottom: stamp.bottom });
    }
    const left = view.defenses ? Math.min(rect.left, level.left) : rect.left;
    const top = view.defenses ? Math.min(rect.top, level.top) : rect.top;
    boxes.push({ target, left, top, right: rect.right, bottom: rect.bottom, dx: 0, dy: 0 });
  }
  function shift(box, dx, dy) {
    if (!box.target) return;
    dx = Math.max(field.left + 3 - box.left, Math.min(field.right - 3 - box.right, dx));
    dy = Math.max(field.top + 3 - box.top, Math.min(field.bottom - 3 - box.bottom, dy));
    box.left += dx;
    box.right += dx;
    box.top += dy;
    box.bottom += dy;
    box.dx += dx;
    box.dy += dy;
  }
  for (const box of boxes) shift(box, 0, 0);
  for (let pass = 0; pass < 6; pass++) {
    let overlaps = 0;
    for (const [i, a] of boxes.entries()) {
      for (let j = 0; j < i; j++) {
        const b = boxes[j];
        if (!a.target && !b.target) continue;
        const x = Math.min(a.right - b.left, b.right - a.left) + 2;
        const y = Math.min(a.bottom - b.top, b.bottom - a.top) + 2;
        if (x < .25 || y < .25) continue;
        overlaps++;
        const amount = Math.min(x, y) / (a.target && b.target ? 2 : 1);
        const dx = x < y ? (a.left < b.left ? -amount : amount) : 0;
        const dy = x < y ? 0 : (a.top < b.top ? -amount : amount);
        shift(a, dx, dy);
        shift(b, -dx, -dy);
      }
    }
    if (!overlaps) break;
  }
  for (const box of boxes) {
    if (box.dx || box.dy) box.target.style.translate = box.dx / mapZoom() + "px " + box.dy / mapZoom() + "px";
  }
  positionDetail();
}
const pinLayout = new ResizeObserver(layoutPins);

function newPin(camp) {
  const button = node("button", "camp-pin");
  button.dataset.campId = camp.id;
  button.setAttribute("aria-controls", "camp-detail");
  button.addEventListener("click", () => selectCamp(view.selected === camp.id ? null : camp.id));
  const mark = node("span", "camp-mark");
  const rank = node("span", "camp-level");
  const label = node("span", "camp-label");
  const name = node("span", "camp-name", camp.name);
  const special = camp.supply ? supply : specials[camp.special];
  if (special) {
    button.dataset.special = camp.supply ? "supply" : camp.special;
    button.title = camp.name + " · " + special.name + " · " + special.effect;
    const badge = node("span", "special-mark", special.mark);
    badge.dataset.name = special.name;
    label.append(badge);
  }
  const troops = metric("trooper");
  troops.group.className = "camp-size";
  label.append(name, troops.group);
  const health = metric("shield");
  const defense = metric("trooper");
  const tag = node("span", "defense-tag");
  tag.append(health.group, defense.group);
  button.append(mark, rank, label, tag);
  el["camp-layer"].append(button);
  const pin = { button, label, mark, rank, name, troops, health, defense };
  pins.set(camp.id, pin);
  pinLayout.observe(label);
  return pin;
}

function renderPins() {
  for (const camp of view.camps.values()) {
    const side = view.factions.get(camp.faction);
    const pin = pins.get(camp.id) ?? newPin(camp);
    if (pin.data && pin.data.visible === camp.visible && pin.data.soldiers === camp.soldiers && pin.data.faction === camp.faction &&
        pin.data.hp === camp.hp && pin.data.level === camp.level) continue;
    const { button, rank, name, troops, health, defense } = pin;
    if (!pin.data) {
      button.style.left = camp.x / view.snapshot.map.width * 100 + "%";
      button.style.top = camp.y / view.snapshot.map.height * 100 + "%";
    }
    if (!pin.data || pin.data.faction !== camp.faction) {
      button.style.setProperty("--side", colorOf(side));
      button.dataset.neutral = !side;
      troops.group.hidden = !side;
    }
    renderFort(pin, camp, side);
    button.dataset.weak = weak(camp);
    text(rank, camp.level);
    const special = camp.supply ? supply : specials[camp.special];
    const hidden = camp.visible === false;
    button.dataset.hidden = hidden;
    button.dataset.crowded = !hidden && camp.soldiers >= 100;
    const details = hidden ? ["兵力与血量未知"] : ["血量 " + camp.hp, "常规满血 " + camp.max_hp, "驻军 " + camp.soldiers];
    button.setAttribute("aria-label", [camp.name, special?.name, side?.name ?? "无主", camp.level + " 级",
      ...details, weak(camp) ? "防守薄弱" : ""].filter(Boolean).join("，"));
    name.dataset.faction = side && !special ? side.mark + "·" : "";
    text(troops.count, hidden ? "?" : numbers.format(camp.soldiers));
    text(health.count, hidden ? "?" : camp.hp);
    text(defense.count, hidden ? "?" : camp.soldiers);
    pin.data = camp;
  }
}

function positionDetail() {
  const { selected } = view;
  if (!selected) return;
  const detail = el["camp-detail"];
  const field = el["atlas-field"];
  const rect = field.getBoundingClientRect();
  const pin = pins.get(selected).button.getBoundingClientRect();
  const x = pin.left + pin.width / 2 - rect.left;
  const y = pin.top + pin.height / 2 - rect.top;
  const width = detail.offsetWidth;
  const height = detail.offsetHeight;
  const gap = Math.max(48, pin.width + 12);
  let left = x + gap;
  let top = y - height / 2;
  if (left + width > field.clientWidth - 8) {
    if (x > width + gap + 8) left = x - width - gap;
    else {
      left = x - width / 2;
      top = y < field.clientHeight / 2 ? y + gap : y - height - gap;
    }
  }
  detail.style.left = Math.max(8, Math.min(left, field.clientWidth - width - 8)) + "px";
  detail.style.top = Math.max(8, Math.min(top, field.clientHeight - height - 8)) + "px";
}

let detailSignature;
function renderSelection() {
  const focus = view.factions.get(view.focus);
  let army;
  if (view.inspectMarch != null) army = view.snapshot.marches.find(m => m.id === view.inspectMarch);
  if (view.inspectAmbush) army = view.snapshot.ambushes.find(a =>
    a.faction === view.inspectAmbush.faction && a.forest === view.inspectAmbush.forest);
  if (!army) view.inspectMarch = view.inspectAmbush = null;
  focusMapArmy(army, view.snapshot?.map);
  el["focus-clear"].hidden = !focus && !army;
  if (focus || army) {
    text(el["focus-label"], army ? armyName(army) : "聚焦" + focus.name);
    el["focus-clear"].style.setProperty("--side", colorOf(focus ?? view.factions.get(army.faction)));
  }
  for (const [id, { button, row }] of roster) {
    const chosen = String(id === view.focus);
    if (row.dataset.chosen === chosen) continue;
    row.dataset.chosen = chosen;
    button.setAttribute("aria-pressed", chosen);
  }
  for (const [id, { button, data }] of pins) {
    const pressed = String(id === view.selected);
    const dim = String(Boolean(focus && data.faction !== view.focus));
    if (button.getAttribute("aria-pressed") !== pressed) button.setAttribute("aria-pressed", pressed);
    if (button.dataset.dim !== dim) button.dataset.dim = dim;
  }
  const detail = el["camp-detail"];
  const camp = view.camps.get(view.selected);
  detail.hidden = !camp;
  if (!camp) {
    if (detailSignature) el["detail-content"].replaceChildren();
    detailSignature = null;
    return;
  }
  const arrivals = view.snapshot.marches.filter(m => m.to === camp.id);
  const tower = camp.special === "watchtower";
  const alerts = (tower ? view.snapshot.marches : arrivals)
    .filter(m => Number.isFinite(m.eta_ticks) && (view.camps.has(m.to) || m.forest != null)
      && (!tower || m.faction !== view.snapshot.view))
    .sort((a, b) => a.eta_ticks - b.eta_ticks);
  const phase = view.snapshot.phase;
  const tactics = view.snapshot.tactics;
  const drop = tactics?.drops.find(item => item.camp === camp.id);
  const notes = (tactics?.effects ?? []).filter(effect => effect.camp === camp.id)
    .map(effect => tactics.catalog.find(card => card.kind === effect.kind)?.name + "生效中");
  if (drop) {
    const tier = { common: "普通", rare: "稀有", legendary: "传说" }[drop.rarity];
    notes.unshift(tier + "锦囊待拾取");
  }
  const signature = JSON.stringify([phase, camp, notes, arrivals.map(m => [m.faction, m.unit, m.count]),
    alerts.map(m => [m.faction, m.unit, m.count, m.to, m.forest, m.eta_ticks])]);
  if (signature === detailSignature) return;
  detailSignature = signature;
  const side = view.factions.get(camp.faction);
  const level = view.snapshot.levels.find(item => item.level === camp.level);
  detail.style.setProperty("--side", colorOf(side));
  const title = node("div", "detail-title", camp.name);
  title.append(node("small", "", (side?.name ?? "无主") + " · " + camp.level + " 级"));
  const rate = numbers.format(camp.soldiers_per_second ?? level.soldiers_per_second) + " 人 / 秒";
  let recruitment = rate;
  if (!side) recruitment = "无主不产兵";
  else if (phase === "waiting") recruitment = "开战后 " + rate;
  else if (phase === "finished") recruitment = "对局已结束";
  else if (camp.soldiers >= camp.recruitment_cap) recruitment = "已达停产人数";
  const hidden = camp.visible === false;
  const metrics = [
    ["血量 / 满血", (hidden ? "?" : camp.hp) + " / " + camp.max_hp],
    ["驻军", hidden ? "?" : numbers.format(camp.soldiers) + " 人"],
    [side?.specials?.includes("granary") ? "产兵（含粮仓）" : "产兵", recruitment],
  ];
  if (side) {
    metrics.push(["停产人数", camp.recruitment_cap], ["升级门槛", camp.upgrade_at_hp ? camp.upgrade_at_hp + " 血" : "已满级"]);
  }
  const list = node("dl");
  for (const [label, value] of metrics) {
    const pair = node("div");
    pair.append(node("dt", "", label), node("dd", "", value));
    list.append(pair);
  }
  const content = el["detail-content"];
  const scroll = content.scrollTop;
  content.replaceChildren(title, list);
  if (notes.length) content.append(node("p", "alert-title", notes.join(" · ")));
  if (hidden) content.append(node("p", "", view.snapshot.view === "public"
    ? "公开视角不显示血量与驻军。" : "此营地在己方视野外。"));
  const special = camp.supply ? supply : specials[camp.special];
  if (special) {
    const note = node("p", "detail-special");
    note.append(node("strong", "", special.name), special.effect);
    content.append(note);
  }
  if (arrivals.length) {
    const groups = arrivals.map(armyName);
    content.append(node("p", "", "正在赶往此地 · " + groups.join("、")));
  }
  if (alerts.length && phase === "running") {
    content.append(node("p", "alert-title", tower ? "瞭望塔预警" : "预计抵达"));
    for (const alert of alerts) {
      const seconds = (alert.eta_ticks * view.snapshot.tick_ms / 1000).toFixed(1);
      const target = view.camps.get(alert.to)?.name ?? "林 " + alert.forest;
      const line = node("div", "arrival");
      line.append(armyName(alert) + " → " + target, node("b", "", seconds + " 秒"));
      content.append(line);
    }
  }
  content.scrollTop = scroll;
  positionDetail();
}

function selectCamp(id) {
  if (!view.snapshot) return;
  view.inspectMarch = view.inspectAmbush = null;
  view.selected = id;
  renderSelection();
  draw({ ...view });
}

function mapMode(defenses) {
  view.defenses = defenses;
  el["show-labels"].disabled = defenses;
  el["show-labels"].checked = defenses || !el["atlas-field"].classList.contains("compact");
  el["atlas-field"].classList.toggle("defenses", defenses);
  el.terrain.setAttribute("aria-pressed", String(!defenses));
  el.defenses.setAttribute("aria-pressed", String(defenses));
  if (!view.snapshot) return;
  renderPins();
  draw({ ...view });
}

function resetMatch(snapshot) {
  view.focus = view.selected = null;
  view.inspectMarch = view.inspectAmbush = null;
  pinLayout.disconnect();
  pinLayout.observe(el["atlas-field"]);
  pins.clear();
  resetMapScale();
  roster.clear();
  previousOwnership = "";
  detailSignature = null;
  el["detail-content"].replaceChildren();
  text(el["focus-label"], "");
  resetLog();
  const selector = el["view-as"];
  selector.replaceChildren();
  if (snapshot.view === "public") {
    selector.append(new Option("公开视角", "public"));
  } else {
    selector.append(new Option("全图视角", ""));
    for (const faction of snapshot.factions) selector.append(new Option(faction.name + "视角", faction.id));
  }
  selector.value = snapshot.view ?? "";
  el["faction-rows"].replaceChildren();
  el["camp-layer"].replaceChildren();
  el["special-guide"].hidden = !snapshot.capital;
  el["neutral-guide"].hidden = !snapshot.capital;
  const seconds = snapshot.capital ? capitalSeconds(snapshot) : null;
  specials.capital.effect = seconds ? `有粮时守满 ${seconds} 秒取胜。断粮暂停，恢复供粮后续计，皇城易主清零。` : "";
  text(el["capital-rule"], seconds ? `守住皇城并保持至少一路供粮，累计 ${seconds} 秒也可获胜。` : "");
  el["supply-links"].replaceChildren();
  for (const id of snapshot.capital?.supply_camps ?? []) {
    const camp = snapshot.camps.find(site => site.id === id);
    const link = node("button");
    link.dataset.id = id;
    link.title = "定位" + camp.name + "，" + supply.effect;
    link.append(node("span", "", camp.name), node("strong"));
    link.addEventListener("click", () => locate(id));
    el["supply-links"].append(link);
  }
  el["special-list"].replaceChildren();
  for (const [type, special] of Object.entries(specials)) {
    const camp = snapshot.camps.find(site => site.special === type);
    if (!camp) continue;
    const link = node("button");
    const stamp = node("span", "special-mark", special.mark);
    stamp.setAttribute("aria-hidden", "true");
    link.append(stamp, node("strong", "", special.name), node("span", "", special.effect), icon("inspect"));
    link.title = "定位" + camp.name;
    link.addEventListener("click", () => {
      el.rules.close();
      locate(camp.id);
    });
    el["special-list"].append(link);
  }
  el.levels.replaceChildren(...snapshot.levels.map(level => {
    const row = node("tr");
    const values = [level.level, level.max_hp, level.upgrade_at_hp ?? "满级",
      level.soldiers_per_second.toFixed(1), level.recruitment_cap];
    row.append(...values.map(value => node("td", "", value)));
    return row;
  }));
}

function render(snapshot, connected) {
  const changed = view.snapshot?.match_id !== snapshot.match_id || view.snapshot?.view !== snapshot.view;
  if (changed) resetMatch(snapshot);
  view.snapshot = snapshot;
  view.factions = new Map(snapshot.factions.map(faction => [faction.id, faction]));
  view.camps = new Map(snapshot.camps.map(camp => [camp.id, camp]));
  if (view.focus && !view.factions.get(view.focus)?.alive) view.focus = null;
  renderStatus(snapshot);
  renderCapital(snapshot);
  renderFactions(snapshot);
  renderPins();
  renderSelection();
  renderLog();
  renderCards(view, pins, locate);
  draw({ ...view }, connected || changed);
  setRunning(snapshot.phase !== "finished");
}

function connect() {
  stream?.close();
  const endpoint = new URL("/api/spectator/stream", location.origin);
  const perspective = el["view-as"].value;
  if (perspective && perspective !== "public") endpoint.searchParams.set("view", perspective);
  if (watchCode) endpoint.searchParams.set("watch", watchCode);
  const source = new EventSource(endpoint);
  stream = source;
  let first = true;
  source.addEventListener("open", () => { first = true; });
  source.addEventListener("battlefield", (event) => {
    if (stream !== source) return;
    let snapshot;
    try {
      snapshot = JSON.parse(event.data);
    } catch {
      return;
    }
    if (typeof snapshot?.match_id !== "string" || !Number.isSafeInteger(snapshot.revision)
        || !Number.isFinite(snapshot.tick_ms) || snapshot.tick_ms <= 0) return;
    const previous = view.snapshot;
    if (previous?.match_id === snapshot.match_id && previous.view === snapshot.view &&
        (snapshot.revision < previous.revision || (snapshot.revision === previous.revision && !first))) return;
    render(snapshot, first);
    first = false;
  });
  source.addEventListener("error", () => {
    if (stream !== source) return;
    setRunning(false);
    status("正在重连", "error");
  });
}

el.pause.addEventListener("click", () => {
  paused = !paused;
  el.pause.setAttribute("aria-pressed", String(paused));
  text(el["pause-label"], paused ? "恢复画面" : "暂停画面");
  el.pause.title = paused ? "回到最新战况" : "只暂停当前画面";
  if (paused) {
    el["view-as"].disabled = true;
    stream?.close();
    stream = null;
    setRunning(false);
    status("已暂停", "paused");
  } else {
    status("连接中", "connecting");
    connect();
  }
});
el["view-as"].addEventListener("change", () => {
  setRunning(false);
  status("切换中", "connecting");
  connect();
});
el.terrain.addEventListener("click", () => mapMode(false));
el["show-labels"].addEventListener("change", () => {
  el["atlas-field"].classList.toggle("compact", !el["show-labels"].checked);
  if (view.snapshot) draw({ ...view });
});
el.defenses.addEventListener("click", () => mapMode(true));
el["capital-watch"].addEventListener("click", () => locate(view.snapshot.capital?.camp));
el["all-events"].addEventListener("click", () => filterLog(false));
el["key-events"].addEventListener("click", () => filterLog(true));
el["army-events"].addEventListener("click", () => filterLog(false, true));
el["see-armies"].addEventListener("click", () => {
  filterLog(false, true);
  el["army-events"].focus();
  el["army-events"].scrollIntoView({ block: "center" });
});
el["focus-clear"].addEventListener("click", () => {
  const trigger = roster.get(view.focus)?.button;
  view.focus = null;
  selectCamp(view.selected);
  trigger?.focus({ preventScroll: true });
});
el["detail-close"].addEventListener("click", () => {
  pins.get(view.selected)?.button.focus({ preventScroll: true });
  selectCamp(null);
});
el["atlas-field"].addEventListener("click", event => {
  if (!event.target.closest("button, .camp-detail")) {
    view.focus = view.selected ? view.focus : null;
    selectCamp(null);
  }
});
document.addEventListener("keydown", event => {
  if (event.key !== "Escape" || document.querySelector("dialog[open]")) return;
  if (view.selected) el["detail-close"].click();
  else if (view.focus) el["focus-clear"].click();
  else if (view.inspectMarch != null || view.inspectAmbush) selectCamp(null);
});
el["rules-open"].addEventListener("click", () => el.rules.showModal());
el["rules-close"].addEventListener("click", () => el.rules.close());

// Only a read-only spectator code may be copied or sent to the spectator stream.
const host = location.hostname.replace(/\.$/, "");
const localOnly = ["localhost", "0.0.0.0", "[::]", "[::1]"].includes(host)
  || host.startsWith("127.") || host.endsWith(".localhost");
const shareUrl = el["share-url"];
let watchCode;
function readShareLink() {
  const value = new URLSearchParams(location.hash.slice(1)).get("watch");
  watchCode = /^[a-f0-9]{32}$/.test(value) ? value : "";
  shareUrl.value = location.origin + "/" + (watchCode ? "#watch=" + watchCode : "");
  el["share-note"].textContent = localOnly
    ? (watchCode ? "此链接仅本机可用，包含本局只读观战码。请勿交给参战方。" : "仅本机可见的公开战况。请从启动终端打开完整观战链接以查看兵力。")
    : watchCode ? "链接含本局只读观战码，可查看各军兵力和伏兵。请只分享给观众。"
      : "同一局域网内可查看公开战局。查看兵力需使用房主分享的观战链接。";
}
readShareLink();
window.addEventListener("hashchange", () => {
  const previous = watchCode;
  readShareLink();
  if (!paused && previous !== watchCode) connect();
});
text(el["share-copy"], localOnly ? "复制本机链接" : "复制链接");
shareUrl.addEventListener("click", () => shareUrl.select());
async function copyLink() {
  let copied = false;
  try {
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(shareUrl.value);
      copied = true;
    }
  } catch { /* Clipboard permission may be unavailable. */ }
  if (!copied) {
    shareUrl.focus();
    shareUrl.select();
    try { copied = document.execCommand("copy"); } catch { /* Selection remains available. */ }
  }
  text(el["share-status"], copied
    ? (localOnly ? "已复制，仅限本机访问。" : "已复制观战链接。")
    : "请手动复制上方链接。");
}
el["share-open"].addEventListener("click", () => {
  text(el["share-status"], "");
  el["share-dialog"].showModal();
  if (!localOnly) copyLink();
});
el["share-copy"].addEventListener("click", copyLink);
el["share-close"].addEventListener("click", () => el["share-dialog"].close());
if (document.fullscreenEnabled) {
  el.fullscreen.hidden = false;
  el.fullscreen.addEventListener("click", async () => {
    try {
      if (document.fullscreenElement) await document.exitFullscreen();
      else await document.documentElement.requestFullscreen();
    } catch {
      el.fullscreen.title = "当前浏览器未允许切换全屏";
    }
  });
  document.addEventListener("fullscreenchange", () => {
    const full = Boolean(document.fullscreenElement);
    el.fullscreen.title = full ? "退出全屏" : "全屏";
    el.fullscreen.setAttribute("aria-label", el.fullscreen.title);
    el.fullscreen.replaceChildren(icon(full ? "leave" : "enter"));
  });
}
initMapScale(layoutPins, positionDetail, selectCamp);
connect();
