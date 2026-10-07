// What each module of the page draws, from what Hydra sent: plain functions
// over an element and the page's state, shared by every shape of the page.
// Game text is set as text, never as markup; a link is drawn and its tap
// handed to `tapped`.

/** A run of styled text; a link's tap goes to `tapped`. */
export function runEl(run, tapped) {
  const el = document.createElement("span");
  el.textContent = run.text;
  if (run.color) el.style.color = run.color;
  else if (run.token) el.style.color = `var(--t-${run.token})`;
  if (run.background) el.style.background = run.background;
  if (run.bold) el.style.fontWeight = "600";
  if (run.mono) el.className = "mono";
  if (run.link) {
    el.classList.add("link");
    el.addEventListener("click", (event) => {
      event.stopPropagation();
      tapped(run.link);
    });
  }
  return el;
}

/** Runs in one element. */
export function runsEl(runs, tapped, tag = "span") {
  const el = document.createElement(tag);
  for (const run of runs) el.append(runEl(run, tapped));
  return el;
}

/** One line of the story or a stream; a line of another stream says which. */
export function lineEl(line, tapped) {
  const el = runsEl(line.runs, tapped, "div");
  el.className = `text-line line ${line.kind}`;
  if (line.stream) el.dataset.stream = line.stream;
  return el;
}

const GAP = { kind: "gap", runs: [{ text: "— lines were lost here —", token: "warning" }] };

/**
 * Numbered lines, as Hydra sends them: `from` the number of the first of
 * `incoming`. Lines from `from` on are replaced, since the last one sent
 * may have changed; a `from` past what is kept means lines were lost, and
 * a gap is marked. At most `max` are kept, oldest dropped. A line kept is
 * the same object until replaced, which is how a log knows what it drew.
 */
export class Lines {
  constructor(max = 1000) {
    this.max = max;
    this.first = null;
    this.lines = [];
  }

  #numbered() {
    return this.lines.filter((line) => !line.unnumbered).length;
  }

  /** Take `incoming` at `from`: whether lines were lost before it. */
  take(from, incoming) {
    if (this.first === null || from < this.first) {
      this.first = from;
      this.lines = [];
    }
    let lost = false;
    if (from > this.first + this.#numbered()) {
      lost = true;
      this.lines.push({ ...GAP, unnumbered: true });
      this.first = from - this.#numbered();
    }
    this.#truncate(from - this.first);
    this.lines.push(...incoming);
    while (this.lines.length > this.max) {
      if (!this.lines.shift().unnumbered) this.first += 1;
    }
    return lost;
  }

  /** Keep only the first `count` numbered lines, and the gaps among them. */
  #truncate(count) {
    let seen = 0;
    let at = 0;
    for (; at < this.lines.length; at += 1) {
      if (this.lines[at].unnumbered) continue;
      if (seen === count) break;
      seen += 1;
    }
    this.lines.length = at;
  }
}

/**
 * A scrolling log of `Lines`, drawn in `el`: it follows the newest while
 * the reader is at the bottom, and stays where the reader scrolled to
 * otherwise. Each update draws only what changed: lines dropped from the
 * front removed, lines replaced or new drawn.
 */
export class LineLog {
  constructor(el, tapped, onScroll = () => {}) {
    this.el = el;
    this.tapped = tapped;
    this.drawn = [];
    el.addEventListener("scroll", () => onScroll(this.atBottom()));
  }

  atBottom() {
    return this.el.scrollHeight - this.el.scrollTop - this.el.clientHeight < 40;
  }

  toBottom() {
    this.el.scrollTop = this.el.scrollHeight;
  }

  /** Draw `lines` whole, at the newest. */
  fill(lines) {
    this.el.replaceChildren();
    this.drawn = [];
    this.update(lines);
    this.toBottom();
  }

  /** Draw what changed in `lines` since last drawn. */
  update(lines) {
    const follow = this.atBottom();
    const now = lines.lines;
    // Dropped from the front.
    while (this.drawn.length && this.drawn[0].line !== now[0]) {
      this.drawn.shift().el.remove();
    }
    // The same up to the first replaced; from there, drawn again.
    let same = 0;
    while (same < this.drawn.length && this.drawn[same].line === now[same]) same += 1;
    for (const gone of this.drawn.splice(same)) gone.el.remove();
    const fragment = document.createDocumentFragment();
    for (const line of now.slice(same)) {
      const el = lineEl(line, this.tapped);
      this.drawn.push({ line, el });
      fragment.append(el);
    }
    this.el.append(fragment);
    if (follow) this.toBottom();
  }
}

/** An empty module's words. */
export function empty(el, text) {
  const p = document.createElement("p");
  p.className = "empty-state";
  p.textContent = text;
  el.replaceChildren(p);
}

function button(text, onClick, className = "") {
  const el = document.createElement("button");
  el.type = "button";
  el.textContent = text;
  if (className) el.className = className;
  el.addEventListener("click", onClick);
  return el;
}

/** The room: its name, description, who and what is in it, the ways out. */
export function renderRoom(el, room, { tapped, go }) {
  el.replaceChildren();
  if (!room) {
    empty(el, "No room seen yet");
    return;
  }
  const title = document.createElement("h3");
  title.className = "room-title";
  title.textContent = room.title || "No room seen yet";
  el.append(title);
  if (room.description.length) {
    const description = runsEl(room.description, tapped, "div");
    description.className = "room-description";
    el.append(description);
  }
  const detail = (label, content) => {
    const row = document.createElement("div");
    row.className = "room-detail";
    const name = document.createElement("span");
    name.className = "detail-label";
    name.textContent = label;
    content.classList.add("detail-content");
    row.append(name, content);
    el.append(row);
  };
  for (const [label, items, kind] of [
    ["Creatures", room.creatures, "room-creature"],
    ["Players", room.players, "room-player"],
    ["Objects", room.objects, "room-object"],
  ]) {
    if (!items.length) continue;
    const content = document.createElement("div");
    items.forEach((item, at) => {
      if (at) content.append(", ");
      const run = runEl(item, tapped);
      run.classList.add("room-entity", kind);
      content.append(run);
    });
    detail(label, content);
  }
  if (room.exits) {
    const exits = document.createElement("div");
    if (!room.exits.length) exits.textContent = "None obvious";
    for (const exit of room.exits) {
      exits.append(button(exit, () => go(exit), "inline-action"));
    }
    detail("Exits", exits);
  }
}

/** The compass's directions, in its grid's order, with what each says. */
const COMPASS = [
  ["up", "UP"], ["northwest", "NW"], ["north", "N"], ["northeast", "NE"],
  ["out", "OUT"], ["west", "W"], [null, ""], ["east", "E"],
  ["down", "DOWN"], ["southwest", "SW"], ["south", "S"], ["southeast", "SE"],
];

/** The compass: each way out lit, a tap going that way. */
export function renderCompass(el, exits, go) {
  if (!el.childElementCount) {
    for (const [direction, label] of COMPASS) {
      if (!direction) {
        const center = document.createElement("span");
        center.className = "compass-center";
        center.setAttribute("aria-hidden", "true");
        el.append(center);
        continue;
      }
      const way = button(label, () => go(direction));
      way.dataset.direction = direction;
      way.setAttribute("aria-label", direction);
      el.append(way);
    }
  }
  const open = new Set(exits || []);
  for (const way of el.querySelectorAll("button[data-direction]")) {
    way.disabled = !open.has(way.dataset.direction);
  }
}

/** The hands, and the spell prepared. */
export function renderHands(el, view, tapped) {
  el.replaceChildren();
  for (const [label, held, plain] of [
    ["Left hand", view?.left, null],
    ["Right hand", view?.right, null],
    ["Prepared", null, view?.prepared || "None"],
  ]) {
    const slot = document.createElement("div");
    slot.className = "hand-slot";
    if (plain !== null) slot.classList.add("prepared-slot");
    const name = document.createElement("span");
    name.className = "slot-label";
    name.textContent = label;
    const what = document.createElement("output");
    if (held) what.append(runsEl(held, tapped));
    else what.textContent = plain ?? "Unknown";
    slot.append(name, what);
    el.append(slot);
  }
}

/** The four gauges and the clocks. */
export function renderVitals(el, view) {
  el.replaceChildren();
  for (const gauge of view?.vitals || []) {
    const row = document.createElement("div");
    row.className = "vital-row";
    row.style.setProperty("--vital-color", `var(--t-${gauge.token})`);
    row.style.setProperty("--vital-percent", `${gauge.percent ?? 0}%`);
    const label = document.createElement("span");
    label.className = "vital-label";
    label.textContent = gauge.label;
    const track = document.createElement("span");
    track.className = "vital-track";
    const fill = document.createElement("span");
    fill.className = "vital-fill";
    track.append(fill);
    const value = document.createElement("output");
    value.textContent =
      gauge.current != null && gauge.max != null
        ? `${gauge.current}/${gauge.max}`
        : gauge.percent != null
          ? `${gauge.percent}%`
          : "--";
    row.append(label, track, value);
    el.append(row);
  }
  const clocks = document.createElement("div");
  clocks.className = "vital-status-grid";
  for (const [label, seconds] of [["Roundtime", view?.roundtime], ["Cast", view?.casttime]]) {
    const clock = document.createElement("output");
    clock.className = "vital-status";
    clock.textContent = `${label}: ${seconds ? `${seconds}s` : "—"}`;
    if (seconds) clock.dataset.level = "warn";
    clocks.append(clock);
  }
  el.append(clocks);
}

/** Seconds as a clock reads them: `4:05`, `1:02:30`. */
export function clockOf(seconds) {
  const h = Math.floor(seconds / 3600);
  const m = Math.floor((seconds % 3600) / 60);
  const s = String(seconds % 60).padStart(2, "0");
  return h ? `${h}:${String(m).padStart(2, "0")}:${s}` : `${m}:${s}`;
}

/** The effects of `lists` (by the game's names), each with its time left. */
export function renderEffects(el, view, lists, emptyText) {
  const effects = (view?.effects || [])
    .filter((list) => lists.includes(list.list))
    .flatMap((list) => list.effects);
  if (!effects.length) {
    empty(el, emptyText);
    return;
  }
  el.replaceChildren();
  for (const effect of effects) {
    const row = document.createElement("div");
    row.className = "effect-entry";
    const name = document.createElement("span");
    name.textContent = effect.text;
    const left = document.createElement("time");
    left.textContent = effect.left == null ? "" : clockOf(effect.left);
    const track = document.createElement("span");
    track.className = "effect-track";
    const fill = document.createElement("span");
    fill.className = "effect-fill";
    fill.style.setProperty("--effect-percent", `${effect.percent}%`);
    track.append(fill);
    row.append(name, left, track);
    el.append(row);
  }
}

/** How a condition looks: its words, and how it reads. */
const CONDITIONS = {
  stunned: ["Stunned", "stunned"],
  bleeding: ["Bleeding", "danger"],
  poisoned: ["Poisoned", "danger"],
  diseased: ["Diseased", "danger"],
  dead: ["Dead", "danger"],
  webbed: ["Webbed", "warn"],
  hidden: ["Hidden", "info"],
  invisible: ["Invisible", "info"],
  joined: ["Joined", "good"],
  silenced: ["Silenced", "warn"],
  calmed: ["Calmed", "warn"],
  standing: ["Standing", "good"],
  kneeling: ["Kneeling", "info"],
  sitting: ["Sitting", "info"],
  prone: ["Prone", "warn"],
};

/** The conditions on now, as pills. */
export function renderConditions(el, view) {
  const on = view?.conditions || [];
  if (!on.length) {
    empty(el, "No conditions reported");
    return;
  }
  el.replaceChildren();
  for (const id of on) {
    const [label, level] = CONDITIONS[id] || [
      id.charAt(0).toUpperCase() + id.slice(1),
      "info",
    ];
    const pill = document.createElement("span");
    pill.className = `condition-pill active condition-${level}`;
    pill.textContent = label;
    el.append(pill);
  }
}

/**
 * The character's hotbars: each bar's buttons in its grid, `columns` to a
 * row, each as it looks now; a tap presses it (`press(bar, id)`).
 */
export function renderHotbars(el, hotbars, press) {
  const bars = hotbars?.bars || [];
  if (!bars.length) {
    empty(el, "No hotbars: hotbars.toml in Hydra's data folder holds them.");
    return;
  }
  el.replaceChildren();
  for (const problem of hotbars.problems || []) {
    const said = document.createElement("p");
    said.className = "hotbar-problem";
    said.textContent = problem;
    el.append(said);
  }
  for (const bar of bars) {
    const title = document.createElement("div");
    title.className = "hotbar-title";
    title.textContent = bar.title || bar.name;
    const grid = document.createElement("div");
    grid.className = "hotbar-grid";
    grid.style.gridTemplateColumns = `repeat(${Math.max(1, bar.columns)}, minmax(0, 1fr))`;
    for (const slot of bar.slots) {
      if (!slot) {
        grid.append(document.createElement("span"));
        continue;
      }
      const el2 = document.createElement("button");
      el2.type = "button";
      el2.className = "hotbar-button";
      el2.textContent = slot.label;
      if (slot.fg) el2.style.color = slot.fg;
      if (slot.bg) el2.style.background = slot.bg;
      if (slot.dim) el2.classList.add("dim");
      if (slot.countdown) {
        const left = document.createElement("span");
        left.className = "hotbar-countdown";
        left.textContent = String(slot.countdown);
        el2.append(left);
      }
      el2.addEventListener("click", () => press(bar.name, slot.id));
      grid.append(el2);
    }
    el.append(title, grid);
  }
}
