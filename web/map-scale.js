// Sizes are relative to the original camp diameter, before the camera transform.
const fortScales = [.2, .3, .45, .6, .8, 1];
const fortNames = ["军帐", "木寨", "军营", "城寨", "城池", "要塞"];
const pennant = "M22 13V1Q29-1 39 5L26 8V13Z";
const roof = "M3 21Q15 20 24 10Q33 20 45 21L40 26H8Z";
const gate = "M3 44L6 28H42L45 44H30V38A6 6 0 0 0 18 38V44Z";
const towers = "M1 44L3 25H13L15 44ZM33 44L35 25H45L47 44ZM0 19L8 12L16 19L13 23H3ZM32 19L40 12L48 19L45 23H35Z";
const forts = [
  pennant + "M1 44L24 10L47 44H31L24 26L17 44Z",
  pennant + "M0 32L24 10L48 32H32L24 22L16 32ZM2 44V35H17V44ZM31 44V35H46V44Z",
  pennant + roof + gate,
  pennant + roof + "M1 27H9V32H14V27H34V32H39V27H47V44H30V38A6 6 0 0 0 18 38V44H1Z",
  "M6 10Q18 9 24 1Q30 9 42 10L37 15H11ZM13 17H35V22H13ZM1 21L12 24H36L47 21L42 28H6Z" + gate,
  towers + "M10 9Q17 8 24 0Q31 8 38 9L34 13H14ZM17 15H31V20H17ZM15 21H33L31 25H17ZM12 28H36V44H29V37A5 5 0 0 0 19 37V44H12Z",
];

export function fortScale(camp) {
  return fortScales[camp.level - 1] ?? 1;
}

export function renderFort({ button, mark, data }, camp, side) {
  if (data && data.level === camp.level && data.faction === camp.faction) return;
  const level = camp.level - 1;
  button.dataset.level = camp.level;
  button.style.setProperty("--fort-scale", fortScale(camp));
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("viewBox", "0 0 48 48");
  svg.setAttribute("aria-hidden", "true");
  const path = document.createElementNS(svg.namespaceURI, "path");
  path.setAttribute("d", forts[level] ?? forts[0]);
  path.setAttribute("fill", "currentColor");
  svg.append(path);
  mark.replaceChildren(svg);
  if (side) {
    const seal = document.createElement("span");
    seal.className = "fort-seal";
    seal.textContent = side.mark;
    mark.append(seal);
  }
  if (!button.dataset.special) button.title = camp.name + " · " + camp.level + "级" + fortNames[level];
}

const field = document.getElementById("atlas-field");
const world = document.getElementById("map-world");
const layer = document.getElementById("camp-layer");
const maxZoom = 5;
let zoom = 1, x = 0, y = 0;
let controls, previousArmy, layoutPins, positionDetail;

export function mapZoom() {
  return zoom;
}

function clamp(value, min, max) {
  return Math.max(min, Math.min(value, max));
}

function moveTo(left, top, scale) {
  const resize = scale !== zoom;
  zoom = scale;
  x = clamp(left, (1 - zoom) * field.clientWidth, 0);
  y = clamp(top, (1 - zoom) * field.clientHeight, 0);
  world.style.transform = `matrix(${zoom}, 0, 0, ${zoom}, ${x}, ${y})`;
  if (resize) {
    world.style.setProperty("--map-zoom", zoom);
    world.style.setProperty("--map-inverse", 1 / zoom);
    world.classList.toggle("zoomed", zoom > 1);
    world.classList.toggle("nearby", zoom >= 1.85);
    controls.reset.textContent = Number(zoom.toFixed(1)) + "×";
    controls.less.disabled = controls.reset.disabled = zoom === 1;
    controls.more.disabled = zoom === maxZoom;
    layoutPins();
  } else {
    positionDetail();
  }
  world.dispatchEvent(new CustomEvent("mapchange", { detail: { x, y, zoom, resize } }));
}

export function resetMapScale() {
  moveTo(0, 0, 1);
}

function centerOn(px, py, factor) {
  const scale = Math.max(zoom, factor);
  moveTo(field.clientWidth / 2 - px * scale, field.clientHeight / 2 - py * scale, scale);
}

export function focusMapPin(button) {
  // On portrait screens leave the upper half free for the selected camp's details.
  const scale = Math.max(zoom, 2.5);
  const anchor = field.clientWidth < 560 ? .68 : .5;
  moveTo(field.clientWidth / 2 - (layer.offsetLeft + button.offsetLeft) * scale,
    field.clientHeight * anchor - (layer.offsetTop + button.offsetTop) * scale, scale);
}

// Inspect a live column once, leaving the observer free to pan afterwards.
export function focusMapArmy(army, map) {
  const key = army && [army.faction, army.id, army.forest].join("/");
  if (key === previousArmy) return;
  previousArmy = key;
  if (!army || !map || !Number.isFinite(army.x) || !Number.isFinite(army.y)) return;
  centerOn(layer.offsetLeft + army.x / map.width * layer.clientWidth,
    layer.offsetTop + army.y / map.height * layer.clientHeight, 2);
}

function zoomAt(next, px = field.clientWidth / 2, py = field.clientHeight / 2) {
  const scale = clamp(next, 1, maxZoom);
  moveTo(px - (px - x) * scale / zoom, py - (py - y) * scale / zoom, scale);
}

function stepZoom(next) {
  const selected = world.querySelector('.camp-pin[aria-pressed="true"]');
  if (selected) {
    const rect = selected.getBoundingClientRect(), frame = field.getBoundingClientRect();
    const px = rect.x + rect.width / 2 - frame.x, py = rect.y + rect.height / 2 - frame.y;
    if (px >= 0 && px <= frame.width && py >= 0 && py <= frame.height) return zoomAt(next, px, py);
  }
  zoomAt(next);
}

function createControls() {
  const bar = document.createElement("div");
  bar.className = "map-controls";
  bar.role = "group";
  bar.setAttribute("aria-label", "地图缩放");
  function control(title, label, onClick, disabled = false) {
    const button = document.createElement("button");
    button.title = title;
    button.setAttribute("aria-label", title);
    button.textContent = label;
    button.disabled = disabled;
    button.addEventListener("click", onClick);
    bar.append(button);
    return button;
  }
  const less = control("缩小地图", "−", () => stepZoom(zoom / 1.4), true);
  const reset = control("恢复全图", "1×", resetMapScale, true);
  const more = control("放大地图", "+", () => stepZoom(zoom * 1.4));
  field.append(bar);
  return { less, reset, more };
}

function enableDrag() {
  const contacts = new Map();
  let start, dragged = false;
  function gesture() {
    const [a, b = a] = contacts.values();
    return { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2, span: Math.hypot(a.x - b.x, a.y - b.y) };
  }
  function pin(event) {
    const frame = field.getBoundingClientRect();
    contacts.set(event.pointerId, { x: event.clientX - frame.left, y: event.clientY - frame.top });
  }
  function rebase() {
    start = { ...gesture(), panX: x, panY: y, zoom };
  }
  world.addEventListener("pointerdown", event => {
    if (event.button !== 0 || contacts.size >= 2) return;
    pin(event);
    dragged = contacts.size === 2;
    rebase();
    const target = event.target.closest(".camp-pin") ?? world;
    target.setPointerCapture(event.pointerId);
  });
  world.addEventListener("pointermove", event => {
    if (!contacts.has(event.pointerId)) return;
    pin(event);
    const current = gesture();
    if (!dragged && Math.hypot(current.x - start.x, current.y - start.y) < 5) return;
    dragged = true;
    if (!start.span && zoom === 1) return;
    world.classList.add("dragging");
    const next = start.span ? clamp(start.zoom * current.span / start.span, 1, maxZoom) : start.zoom;
    moveTo(current.x - (start.x - start.panX) * next / start.zoom,
      current.y - (start.y - start.panY) * next / start.zoom, next);
  });
  function end(event) {
    if (!contacts.delete(event.pointerId)) return;
    if (contacts.size) rebase();
    else world.classList.remove("dragging");
  }
  for (const type of ["pointerup", "pointercancel", "lostpointercapture"]) world.addEventListener(type, end);
  world.addEventListener("click", event => {
    if (dragged && event.detail) event.stopImmediatePropagation();
  }, true);
}

export function initMapScale(layout, reposition, selectCamp) {
  layoutPins = layout;
  positionDetail = reposition;
  controls = createControls();
  enableDrag();
  world.addEventListener("wheel", event => {
    if (!event.deltaY || (zoom === 1 && event.deltaY > 0 && !event.ctrlKey)) return;
    event.preventDefault();
    const rect = field.getBoundingClientRect();
    const delta = event.deltaY * (event.deltaMode ? 24 : 1);
    zoomAt(zoom * Math.exp(-clamp(delta, -240, 240) * .0025), event.clientX - rect.left, event.clientY - rect.top);
  }, { passive: false });
  world.addEventListener("dblclick", event => {
    const pin = event.target.closest(".camp-pin");
    if (!pin) return;
    selectCamp(pin.dataset.campId);
    focusMapPin(pin);
  });
  world.addEventListener("focusin", event => {
    const pin = event.target.closest(".camp-pin:focus-visible");
    if (!pin || zoom === 1) return;
    const box = pin.getBoundingClientRect(), rect = field.getBoundingClientRect();
    if (box.left < rect.left || box.right > rect.right || box.top < rect.top || box.bottom > rect.bottom) {
      centerOn(layer.offsetLeft + pin.offsetLeft, layer.offsetTop + pin.offsetTop, zoom);
    }
  });
  let width = field.clientWidth, height = field.clientHeight;
  new ResizeObserver(() => {
    if (width && height && zoom > 1) moveTo(x * field.clientWidth / width, y * field.clientHeight / height, zoom);
    width = field.clientWidth;
    height = field.clientHeight;
  }).observe(field);
}
