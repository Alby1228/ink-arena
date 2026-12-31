// Read-only. Timers use the game clock so pauses, replays and reconnects agree.
const tiers = { common: "普通", rare: "稀有", legendary: "传说" };
const targets = { camp: "营地", march: "行军", point: "区域", bridge: "桥梁", forest: "森林" };

// Small ink silhouettes paired with a finer engraved line, also used on the map.
const engravings = {
  pouch: [
    "M9 4q5 3 8-1l4 3 6-2-4 7H13zM12 14h12q9 8 6 14-3 5-12 5T5 27q-1-6 7-13m6 2-6 6 6 7 6-7z",
    "M11 12h13q9-6 8 0-1 3-8 0l7 6M7 10q3-2 6 2l-8 5M18 20v5m-2-3h4",
  ],
  haste: [
    "M2 15h12L20 6l6-4-1 5 7 3 1 10-5 1-5-5q-10 3-9 13l3 3H4l5-4 2-5H5l6-3 5-1 3-2H5zM5 12l8-5 2 2-3 3zM25 12l4 2-1-3z",
    "M15 31q-1-10 6-12m0 5-2 6m7-14 5-3M1 26h5M5 6l5-1",
  ],
  recruit: [
    "M5 17h26l-3-4q-1-7-8-8l1-4h-6l1 4q-8 2-8 8zM13 8l3-1-1 8h-3zM10 19h16l1 8-4-2-4 5h-2l-4-5-4 2zm3 1 1 3h8l1-3z",
    "M3 17h30M12 27l-8 3-1 3h30l-1-3-8-3m-12 0 5 5m7-5-5 5",
  ],
  levy: [
    "m2 8 1-3 24 14-1 3zM34 8l-1-3L9 19l1 3zM4 18q2 4 14 4t14-4l-1 10q-3 4-13 4T5 28zm4 5 2 6h2l-1-5zm20 0-3 1-1 5h2zm-11 1v6h2v-6z",
    "M6 14q11-4 24 0M5 16q12 6 26 0M8 7l5 1M28 7l-5 1M18 3v4",
  ],
  volley: [
    "M3 29l4-9 2 3L24 8l1-5 4-2-1 5 5-1-2 4-5 1-15 15 3 2zm12 3 3-7 2 2 10-10 1-4 3 2-3 4-9 10 2 2zM2 18l1-8 2 2 9-9 4-1-1 3-10 9 2 1z",
    "M2 25l4-5m7 11 1-2m17-6-6 6M5 7l3-3",
  ],
  fire: [
    "M7 29Q0 24 7 10q1 7 4 6Q20 9 16 1q11 7 9 16l5-7q6 18-6 21 5-8-5-11 2 4-4 7v5q-4-2-4-11-4 3-4 8z",
    "M3 32h9m9 0h11M15 15l4-5m9 13 1-3M8 3l3 6m15-3 2-3",
  ],
  blockade: [
    "M6 15 10 6h16l3 9h-4l-2-6H13l-3 6zm-4 2h32v4H2zm3 5h4v5h14v3H6zM29 4l3 1L8 34H3z",
    "M27 20a6 6 0 1 1-1 0h1m0 1v10m-5-5h10M11 11h14m-9-3v6M4 8l3-5",
  ],
  slow: [
    "M4 3h28l-4 4H8zm6 7h16l-6 8 7 9H9l7-9zm4 2 4 4 4-4zm4 8-3 4h6zM4 33h28l-4-4H8z",
    "M8 6q-1 7 7 12-8 6-7 12M28 6q1 7-7 12 8 6 7 12M4 13v10m28-10v10",
  ],
  scout: [
    "M1 18Q18-4 35 18 18 40 1 18m4 0q13 14 26 0Q18 4 5 18m7 0a6 6 0 0 0 12 0 6 6 0 0 0-12 0m6-3a2 2 0 1 0 4 0 2 2 0 0 0-4 0",
    "M18 2v3M9 4l2 3m16-3-2 3M18 34v-3m-9 1 2-3m16 3-2-3",
  ],
  sacrifice: [
    "M3 14h15l-5 7 5 3-7 6q-7-4-8-16m20 0h10q-2 17-14 17l5-8-6-3zM7 12l3-4h6V5h4v3h5l4 4z",
    "M8 18q0 4 3 6M28 21l-3 5M3 19H1v-6h2m30 6h2v-6h-2M5 7 2 3m26 3 4-4M13 33l6-5",
  ],
  demolish: [
    "M2 20q5-5 13-6l-4 5 4 2-8 2-3 6H2zm21-6q8 1 11 6v9h-3l-3-6-8-3 5-1zM21 1l-7 9h4l-3 6 8-9h-5z",
    "M3 17v-6m6 3V8m18 6V8m6 9v-6M3 14l9-4m12 0 9 4M8 28l6 1 5-3 5 3h4M5 32l10 1 4-2 6 2h8",
  ],
  flood: [
    "M1 29q7-4 8-13Q11 2 24 5q7 1 7 10l-4-3-1 5-4-5q-8 3-2 9 8 7 14-2l-1 6q-6 5-14 1l-5-2-6 5zM4 32l10-5 9 4 11-3-2 4-10 2-8-3-5 2z",
    "M5 22l2-10M11 6l5-3M3 15l1-3m8 9q3-14 11-12M31 5l2 3m-9 12 2 1",
  ],
  wildfire: [
    "M11 30Q2 28 7 12l4 5Q10 10 18 1q-2 8 7 14l2-7q10 21-6 23l3-5h-4l3-4-5-10-5 10 3-1-5 6h4z",
    "M18 20v13M4 33h28M3 26Q1 22 3 17m3-8 3-6m21 25 3-3m-9-15-2-5",
  ],
};

function tag(name, className, label) {
  const item = document.createElement(name);
  if (className) item.className = className;
  if (label != null) item.textContent = label;
  return item;
}

function svg(name, attrs) {
  const item = document.createElementNS("http://www.w3.org/2000/svg", name);
  for (const [key, value] of Object.entries(attrs)) item.setAttribute(key, value);
  return item;
}

function seal(kind = "pouch") {
  const [ink, line] = engravings[kind] ?? engravings.pouch;
  const stamp = svg("svg", { class: "tactic-stamp", viewBox: "0 0 36 36", "aria-hidden": true });
  stamp.append(svg("path", { d: ink, "fill-rule": "evenodd" }), svg("path", { d: line, fill: "none" }));
  return stamp;
}

function timer(tick, prefix = "", suffix = " 秒") {
  const time = tag("time");
  time.dataset.until = tick;
  time.dataset.prefix = prefix;
  time.dataset.suffix = suffix;
  return time;
}

function updateTimers(root, snapshot) {
  for (const time of root.querySelectorAll("[data-until]")) {
    const { until, prefix, suffix } = time.dataset;
    const seconds = Math.max(0, Math.ceil((Number(until) - snapshot.tick) * snapshot.tick_ms / 1000));
    const label = seconds + suffix;
    const text = seconds || !time.dataset.ready ? prefix + label : time.dataset.ready;
    if (time.textContent !== text) time.textContent = text;
  }
}

function ranked(label, tier) {
  const item = tag("span", "tactic-grade", label);
  item.dataset.tier = tier;
  return item;
}

function cardTitle(card) {
  return tiers[card.rarity] + " · " + card.name + "　" + card.description;
}

function catalog(tactics) {
  const pages = tag("section", "tactic-library");
  pages.append(tag("p", "meta", "开局每军得 1 张锦囊，此后每 30 秒可三选一。手牌上限 3 张，用计后冷却 10 秒。"),
    tag("p", "meta", "每 45 秒有两座营地掉落锦囊。手牌有空位时，派兵抵达即可拾取。"));
  for (const [tier, name] of Object.entries(tiers).reverse()) {
    const part = tag("section");
    part.append(tag("h3", "", name));
    part.dataset.tier = tier;
    for (const card of tactics.catalog.filter(entry => entry.rarity === tier)) {
      const sheet = tag("div", "tactic-entry");
      sheet.dataset.kind = card.kind;
      sheet.tabIndex = -1;
      const label = tag("strong", "", card.name);
      label.append(tag("small", "", targets[card.target]));
      sheet.append(seal(card.kind), label, tag("p", "", card.description));
      part.append(sheet);
    }
    pages.append(part);
  }
  return pages;
}

function cardList(kinds, deck) {
  const list = tag("div", "tactic-list");
  if (!kinds.length) list.append(tag("span", "meta", "—"));
  for (const kind of kinds) {
    const card = deck.get(kind);
    if (!card) continue;
    const link = tag("button", "tactic-card");
    link.dataset.tier = card.rarity;
    link.dataset.kind = card.kind;
    link.title = cardTitle(card);
    link.setAttribute("aria-label", cardTitle(card) + " 查看图鉴");
    link.append(seal(kind), tag("span", "", card.name), tag("small", "", tiers[card.rarity]));
    list.append(link);
  }
  return list;
}

function handTable(view, hands, deck) {
  const { snapshot } = view;
  const board = tag("section", "tactic-board");
  if (snapshot.view === "public") {
    board.append(tag("p", "meta", "公开视角隐藏各军手牌和候选锦囊。"));
    return board;
  }
  if (!hands.length) {
    board.append(tag("p", "meta", "当前视角下暂无手牌。"));
    return board;
  }
  const header = tag("div", "tactic-row meta");
  const next = tag("span", "", "三选一");
  if (snapshot.phase === "running") next.append(timer(snapshot.tactics.next_offer_tick, "", " 秒后刷新"));
  header.append(tag("span", "", "阵营"), tag("span", "", "手牌"), next);
  board.append(header);
  for (const hand of hands) {
    const side = view.factions.get(hand.faction);
    if (!side) continue;
    const row = tag("div", "tactic-row");
    const faction = tag("div", "tactic-identity");
    const name = tag("strong", "", side.name);
    name.style.setProperty("--side", side.color);
    faction.append(name);
    if (!side.alive) faction.append(tag("span", "meta", "已出局"));
    else if (snapshot.phase === "running") {
      const delay = timer(hand.cooldown_until, "冷却 ");
      delay.dataset.ready = hand.cards.length ? "就绪" : "无手牌";
      faction.append(delay);
    }
    row.append(faction, cardList(hand.cards, deck), cardList(hand.choices, deck));
    board.append(row);
  }
  return board;
}

function campLink(camp) {
  const button = tag("button", "tactic-target", camp.name);
  button.dataset.camp = camp.id;
  button.title = "定位" + camp.name;
  const icon = svg("svg", { class: "icon", "aria-hidden": true });
  icon.append(svg("use", { href: "#inspect" }));
  button.append(icon);
  return button;
}

function battlefieldInfo(view, deck) {
  const { snapshot, factions, camps } = view;
  const { effects, drops, next_drop_tick } = snapshot.tactics;
  const info = tag("section", "tactic-field");
  const heading = tag("h3", "", "锦囊掉落");
  if (snapshot.phase === "running") heading.append(timer(next_drop_tick, "", " 秒后刷新"));
  const sites = tag("div", "tactic-sites");
  for (const drop of drops) {
    const camp = camps.get(drop.camp);
    if (!camp) continue;
    const link = tag("span", "tactic-site");
    link.dataset.tier = drop.rarity;
    link.append(seal(), ranked(tiers[drop.rarity], drop.rarity), campLink(camp));
    if (drop.expires_tick !== next_drop_tick) link.append(timer(drop.expires_tick, "", " 秒后消失"));
    sites.append(link);
  }
  if (!drops.length) sites.append(tag("p", "meta", "场上暂无可拾取的锦囊。"));
  info.append(heading, sites);
  if (effects.length) info.append(tag("h3", "", "生效中"));
  for (const effect of effects) {
    const card = deck.get(effect.kind);
    if (!card) continue;
    const entry = tag("div", "tactic-effect");
    entry.title = card.description;
    entry.dataset.tier = card.rarity;
    const name = tag("span", "", factions.get(effect.faction)?.name ?? "未知");
    const camp = camps.get(effect.camp);
    const where = effect.march != null ? "行军 " + effect.march
      : effect.bridge != null ? ["北桥", "南桥"][effect.bridge] ?? effect.bridge + " 号桥"
      : effect.forest != null ? effect.forest + " 号林"
      : effect.x != null && effect.y != null ? "（" + Math.round(effect.x) + "，" + Math.round(effect.y) + "）" : "";
    entry.append(seal(card.kind), name, ranked(card.name, card.rarity), camp ? campLink(camp) : tag("span", "meta", where),
      timer(effect.expires_tick, "余 "));
    info.append(entry);
  }
  return info;
}

function dispatches(events, tickMs) {
  const block = tag("section", "tactic-history");
  if (events.length) block.append(tag("h3", "", "用计纪事"));
  for (const event of events) {
    const row = tag("p");
    const total = Math.floor(event.tick * tickMs / 1000);
    const clock = Math.floor(total / 60) + ":" + String(total % 60).padStart(2, "0"); // taste-skill-ignore: clock
    row.append(tag("time", "", clock), event.message);
    block.append(row);
  }
  return block;
}

function setup(host, locate) {
  const show = tag("button", "tactic-open");
  show.setAttribute("aria-haspopup", "dialog");
  const notice = tag("span", "meta");
  const arrow = svg("svg", { class: "icon", viewBox: "0 0 24 24", "aria-hidden": true });
  arrow.append(svg("path", { d: "M9 5l7 7-7 7" }));
  show.append(seal(), tag("strong", "", "锦囊"), notice, arrow);
  host.replaceChildren(show);
  const modal = tag("dialog");
  modal.id = "tactic-dialog";
  modal.setAttribute("aria-labelledby", "tactic-title");
  modal.innerHTML = '<header><h2 id="tactic-title" tabindex="-1" autofocus>锦囊</h2>' +
    '<button aria-pressed="true">战况</button><button aria-pressed="false">图鉴</button>' +
    '<button aria-label="关闭锦囊"><svg class="icon" aria-hidden="true"><use href="#close"/></svg></button></header>';
  modal.querySelector("h2").prepend(seal());
  const [live, guide, close] = modal.querySelectorAll("button");
  const report = tag("div", "tactic-scroll");
  const history = tag("div");
  const library = tag("div", "tactic-scroll");
  const overview = tag("div");
  report.append(overview, history);
  modal.append(report, library);
  document.body.append(modal);
  const switchPage = showGuide => {
    report.hidden = showGuide;
    library.hidden = !showGuide;
    live.setAttribute("aria-pressed", String(!showGuide));
    guide.setAttribute("aria-pressed", String(showGuide));
  };
  show.addEventListener("click", () => {
    switchPage(false);
    modal.showModal();
    report.scrollTop = 0;
  });
  live.addEventListener("click", () => switchPage(false));
  guide.addEventListener("click", () => {
    switchPage(true);
    library.scrollTop = 0;
  });
  close.addEventListener("click", () => modal.close());
  modal.addEventListener("keydown", event => {
    if (event.key === "Escape") event.stopPropagation();
  });
  modal.addEventListener("click", event => {
    if (event.target === modal) {
      const r = modal.getBoundingClientRect();
      if (event.clientX < r.left || event.clientX > r.right || event.clientY < r.top || event.clientY > r.bottom) modal.close();
    }
    const button = event.target.closest("button");
    if (button?.dataset.camp) {
      modal.close();
      locate(button.dataset.camp);
    } else if (button?.dataset.kind) {
      const entry = [...library.querySelectorAll("[data-kind]")].find(card => card.dataset.kind === button.dataset.kind);
      if (!entry) return;
      switchPage(true);
      entry.focus({ preventScroll: true });
      entry.scrollIntoView({ block: "center" });
    }
  });
  return { modal, notice, overview, library, history };
}

const zoneMarks = {
  flood: "M15 32q7-8 15 0t15 0t15 0M67 23q7-7 14 0t12 0M57 63q8-8 16 0t16 0t16 0M6 54q7-9 14 0t14 0t14 0M21 80q8-7 16 0t16 0M46 92q7-7 14 0t14 0t14 0",
  slow: "M13 45l7 6 7-6m-14 9 7 6 7-6M85 45l7 6 7-6m-14 9 7 6 7-6M49 84l7 6 7-6m-14 9 7 6 7-6",
  scout: "M2 56h14m80 0h14M56 98v12M17 18l6 6m66 65 6 6m-78 0 6-6m66-65 6-6",
};

// Place each countdown on a clear part of the boundary. World coordinates
// preserve this placement when the map is zoomed, panned or resized.
function placeFlag(flag, item, map, anchors) {
  let best = -Infinity;
  let chosen;
  for (let step = 0; step < 12; step++) {
    const a = Math.PI * step / 6;
    const dx = .94 * Math.sin(a), dy = -.94 * Math.cos(a);
    const x = item.x + item.radius * dx, y = item.y + item.radius * dy;
    const gap = Math.min(x, y, map.width - x, map.height - y,
      ...anchors.map(point => Math.hypot((point.x - x) * .65, point.y - y)));
    if (gap <= best) continue;
    best = gap;
    chosen = { x, y };
    flag.style.left = (1 + dx) * 50 + "%";
    flag.style.top = (1 + dy) * 50 + "%";
    if (gap >= map.height * .08) break;
  }
  if (chosen) anchors.push(chosen);
}

function clearEffects(pins) {
  panel.areas?.remove();
  for (const { button } of pins.values()) {
    button.querySelector(".tactic-marks")?.remove();
    button.removeAttribute("aria-description");
  }
}

function paintEffects(snapshot, pins, deck) {
  const { map, tactics, terrain } = snapshot;
  const overlay = tag("div", "tactic-areas");
  overlay.setAttribute("aria-hidden", "true");
  clearEffects(pins);
  document.getElementById("camp-layer").prepend(overlay);
  const anchors = snapshot.camps.map(camp => ({ x: camp.x, y: camp.y + .02 * map.height }));
  for (const item of [...tactics.drops, ...tactics.effects]) {
    const card = deck.get(item.kind);
    const pin = pins.get(item.camp);
    if (pin) {
      let marks = pin.button.querySelector(".tactic-marks");
      if (!marks) {
        marks = tag("span", "tactic-marks");
        pin.button.append(marks);
      }
      const badge = ranked("", card?.rarity ?? item.rarity);
      badge.append(seal(item.kind));
      badge.title = card ? cardTitle(card) : tiers[item.rarity] + "锦囊待拾取";
      marks.append(badge);
      pin.button.setAttribute("aria-description", [...marks.children].map(mark => mark.title).join("，"));
      continue;
    }
    let { x, y, radius, kind } = item;
    if (kind === "demolish") {
      const bridge = terrain?.bridges[item.bridge];
      if (!bridge) continue;
      x = (bridge.a.x + bridge.b.x) / 2;
      y = (bridge.a.y + bridge.b.y) / 2;
    } else if (kind === "wildfire") {
      const forest = terrain?.forests[item.forest];
      if (!forest) continue;
      ({ x, y } = forest);
    } else if (!zoneMarks[kind] || !radius) continue;
    if (!Number.isFinite(x) || !Number.isFinite(y)) continue;
    const zone = tag("span", "tactic-zone");
    zone.dataset.kind = kind;
    zone.style.left = x / map.width * 100 + "%";
    zone.style.top = y / map.height * 100 + "%";
    const flag = tag("span", "tactic-flag");
    flag.append(seal(kind), timer(item.expires_tick, "", "s"));
    if (zoneMarks[kind]) {
      zone.style.width = 2 * radius / map.width * 100 + "%";
      zone.style.height = 2 * radius / map.height * 100 + "%";
      const art = svg("svg", { viewBox: "0 0 112 112", preserveAspectRatio: "none" });
      art.append(svg("circle", { cx: 56, cy: 56, r: 55.5 }), svg("path", { d: zoneMarks[kind] }));
      zone.append(art);
      placeFlag(flag, item, map, anchors);
    }
    zone.append(flag);
    overlay.append(zone);
  }
  return overlay;
}

function headline(snapshot, hands) {
  const { drops, effects, next_offer_tick, next_drop_tick } = snapshot.tactics;
  if (snapshot.phase === "waiting") return hands.length ? "开局手牌与图鉴" : "查看图鉴";
  if (snapshot.phase === "finished") return "查看终局";
  const pending = hands.filter(hand => hand.choices.length).length;
  const facts = [];
  if (pending) facts.push(pending + " 军待选");
  if (effects.length) facts.push(effects.length + " 计生效");
  if (drops.length) facts.push(drops.length + " 处掉落");
  if (facts.length) return facts.join("　");
  return snapshot.view === "public" ? timer(next_drop_tick, "", " 秒后投放") : timer(next_offer_tick, "", " 秒后选牌");
}

let panel;
export function renderCards(view, pins, locate) {
  const { snapshot } = view;
  const { tactics, match_id, phase } = snapshot;
  const host = document.getElementById("tactics");
  if (!host) return;
  host.hidden = !tactics;
  if (!tactics) {
    if (panel) {
      panel.modal.close();
      panel.modal.remove();
      host.replaceChildren();
      clearEffects(pins);
      panel = null;
    }
    return;
  }
  panel ??= setup(host, locate);
  const identity = JSON.stringify([match_id, snapshot.view]);
  if (panel.identity !== identity) {
    panel.modal.close();
    panel.identity = identity;
    panel.library.replaceChildren(catalog(tactics));
    panel.version = panel.mapKey = panel.logKey = null;
  }
  const hands = tactics.hands.filter(hand => !snapshot.view || snapshot.view === hand.faction);
  const mapKey = JSON.stringify([tactics.effects, tactics.drops]);
  const version = JSON.stringify([phase, hands, snapshot.factions.map(side => side.alive), mapKey,
    tactics.next_offer_tick, tactics.next_drop_tick]);
  if (version !== panel.version || !panel.areas?.isConnected) {
    const deck = new Map(tactics.catalog.map(card => [card.kind, card]));
    if (mapKey !== panel.mapKey || !panel.areas?.isConnected) {
      panel.areas = paintEffects(snapshot, pins, deck);
      panel.mapKey = mapKey;
    }
    panel.notice.replaceChildren(headline(snapshot, hands));
    panel.overview.replaceChildren(handTable(view, hands, deck), battlefieldInfo(view, deck));
    panel.version = version;
  }
  const recent = snapshot.events.filter(event => event.kind === "card" ||
    event.kind === "draw" && (!snapshot.view || snapshot.view === event.faction)).slice(-5).reverse();
  const logKey = recent.map(event => event.id).join("/");
  if (logKey !== panel.logKey) {
    panel.history.replaceChildren(dispatches(recent, snapshot.tick_ms));
    panel.logKey = logKey;
  }
  updateTimers(host, snapshot);
  updateTimers(panel.overview, snapshot);
  updateTimers(panel.areas, snapshot);
}
