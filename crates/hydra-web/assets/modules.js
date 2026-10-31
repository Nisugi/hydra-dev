// What each module of the page draws, from what Hydra sent: plain functions
// over an element and the page's state, shared by every shape of the page.
// Game text is set as text, never as markup; a link is drawn and its tap
// handed to `tapped`.

/** Each prompt character's look, `{ fg, bg }`, as the theme gives them. */
let promptLooks = {};

/** Wear the theme's prompt colours, as its message gives them. */
export function wearPrompt(looks) {
  promptLooks = looks || {};
}

/**
 * The game's prompt a character at a time, each in its look from the
 * theme, one with none faint: as Hydra's windows draw it.
 */
function promptEl(run) {
  const el = document.createElement("span");
  for (const character of run.text) {
    const span = document.createElement("span");
    span.textContent = character;
    const look = promptLooks[character];
    span.style.color = look?.fg ?? "var(--t-muted)";
    if (look?.bg) span.style.background = look.bg;
    el.append(span);
  }
  return el;
}

/** A run of styled text; a link's tap goes to `tapped`. */
export function runEl(run, tapped) {
  if (run.prompt) return promptEl(run);
  const el = document.createElement("span");
  el.textContent = run.text;
  if (run.color) el.style.color = run.color;
  // A line named one by one: the theme's colour for its name, else its kind's.
  else if (run.named) el.style.color = `var(--n-${run.named}, var(--t-${run.token}))`;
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

/**
 * Where a picture in the story may come from on the page: an https address,
 * or a data URI of the four kinds. Hydra sends no other; the page holds to
 * it too.
 */
export const PICTURE_SOURCE = /^(https:\/\/|data:image\/(png|jpeg|gif|webp);base64,)/i;

/**
 * One line of the story or a stream; a line of another stream says which.
 * A picture line is its picture; one with neither picture nor words, its
 * pictures switched off, is there and takes no room.
 */
export function lineEl(line, tapped) {
  if (line.kind === "picture" && line.picture && PICTURE_SOURCE.test(line.picture.src)) {
    return pictureEl(line, tapped);
  }
  if (line.kind === "help" && Array.isArray(line.help)) return helpEl(line.help);
  const el = runsEl(line.runs, tapped, "div");
  el.className = `text-line line ${line.kind}`;
  if (line.stream) el.dataset.stream = line.stream;
  if (line.kind === "picture" && !line.runs.length) el.hidden = true;
  // A line the story leaves out: a fight told briefly or hidden.
  if (line.kind === "left") el.hidden = true;
  return el;
}

/**
 * Help in two columns: each command in the accent colour and the
 * fixed-width font, what it does beside it, wrapping in its own column; a
 * heading over its commands, a note across both.
 */
function helpEl(parts) {
  const el = document.createElement("div");
  el.className = "line help";
  for (const part of parts) {
    if ("heading" in part) {
      const heading = document.createElement("div");
      heading.className = "help-heading";
      heading.textContent = part.heading;
      el.append(heading);
    } else if ("note" in part) {
      const note = document.createElement("div");
      note.className = "help-note";
      note.textContent = part.note;
      el.append(note);
    } else if (part.entry) {
      const command = document.createElement("span");
      command.className = "help-command mono";
      command.textContent = part.entry.command;
      const says = document.createElement("span");
      says.className = "help-says";
      says.textContent = part.entry.says;
      el.append(command, says);
    }
  }
  return el;
}

/**
 * A picture line: the picture at the size it asked, never wider than the
 * page; its words in its place if it does not come.
 */
function pictureEl(line, tapped) {
  const el = document.createElement("div");
  el.className = "line picture";
  const { src, alt, width, height } = line.picture;
  const img = document.createElement("img");
  img.alt = alt || "";
  if (alt) img.title = alt;
  if (width) img.style.width = `${width}px`;
  if (height) img.style.height = `${height}px`;
  img.loading = "lazy";
  img.decoding = "async";
  img.referrerPolicy = "no-referrer";
  img.addEventListener("error", () => {
    const words = runsEl(line.runs, tapped);
    el.className = "text-line line picture";
    el.replaceChildren(words);
  });
  img.src = src;
  el.append(img);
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
    // Whether the reader was at the newest line when last seen, as a
    // change of size moves the bottom away from them.
    this.following = true;
    el.addEventListener("scroll", () => {
      this.following = this.atBottom();
      onScroll(this.following);
    });
  }

  /** The log's box changed size: back to the newest line if the reader was there. */
  resized() {
    if (this.following) this.toBottom();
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
    this.foldPrompts();
    if (follow) this.toBottom();
  }

  /**
   * The story's prompts folded as every front end folds them (Hydra's
   * `hydra_ui::story::Prompts`): one with nothing to read since the last
   * drawn is folded away, unless its words changed. A game line read, or
   * Hydra's own words, earn the next; what was typed, a gap and a picture
   * do not. Here, not in Hydra, because the browser decides which streams'
   * lines it keeps out of the story. Drawn again whenever that changes.
   */
  foldPrompts() {
    let since = false;
    let last = null;
    for (const { line, el } of this.drawn) {
      const text = (line.runs ?? []).map((run) => run.text).join("");
      switch (line.kind) {
        case "prompt": {
          const changed = last === null || last.trim() !== text.trim();
          const draws = since || changed;
          if (draws) last = text;
          since = false;
          el.classList.toggle("folded", !draws);
          break;
        }
        case "game":
          if (text.trim() !== "" && shown(el)) since = true;
          break;
        case "hydra":
          if (shown(el)) since = true;
          break;
        case "said":
        case "help":
          since = true;
          break;
        default:
          break;
      }
    }
  }
}

/** Whether `el` is drawn: not kept out of the story by a stream's rule. */
function shown(el) {
  if (typeof el.checkVisibility === "function") return el.checkVisibility();
  return el.offsetParent !== null;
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
export const CONDITIONS = {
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
 * The spells the game lists for the character, under their circles as
 * the game's Spells window lists them: each number, and its name the
 * game's link to it.
 */
export function renderSpells(el, view, tapped) {
  if (!view) {
    empty(el, "Spells unknown");
    return;
  }
  if (!view.spells?.length) {
    empty(el, "No spells listed");
    return;
  }
  el.replaceChildren();
  let circle;
  for (const spell of view.spells) {
    if (spell.circle !== circle) {
      circle = spell.circle;
      if (circle) {
        const heading = document.createElement("div");
        heading.className = "spell-circle";
        heading.textContent = circle.toUpperCase();
        el.append(heading);
      }
    }
    const row = document.createElement("div");
    row.className = "spell-row";
    const number = document.createElement("span");
    number.className = "spell-number";
    number.textContent = String(spell.number);
    row.append(number, runEl(spell.name, tapped));
    el.append(row);
  }
}

/** What the merchants module says while no merchant is at work. */
export const NO_MERCHANTS = "No Ebon Gate merchants working right now.";

/**
 * The Ebon Gate merchants at work, newest first, as Hydra sends them: each
 * one's name and time left, where they work, their announcement with its
 * links, and their rules folded. Rules opened stay open as the view comes
 * again.
 */
export function renderMerchants(el, view, tapped) {
  if (!view) {
    empty(el, "Ebon Gate merchants unknown");
    return;
  }
  if (!view.merchants?.length) {
    empty(el, NO_MERCHANTS);
    return;
  }
  const opened = new Set(
    [...el.querySelectorAll("details.merchant-rules[open]")].map((rules) => rules.dataset.merchant),
  );
  el.replaceChildren();
  for (const merchant of view.merchants) {
    const key = merchant.name.toLowerCase();
    const entry = document.createElement("div");
    entry.className = "merchant";
    const head = document.createElement("div");
    head.className = "merchant-head";
    const name = document.createElement("strong");
    name.textContent = merchant.name;
    head.append(name);
    if (merchant.status) {
      const word = document.createElement("span");
      word.className = "muted";
      word.textContent = merchant.status;
      head.append(word);
    }
    if (merchant.left != null) {
      const left = document.createElement("time");
      left.textContent = `${clockOf(merchant.left)} left`;
      head.append(left);
    }
    entry.append(head);
    if (merchant.room) {
      const room = document.createElement("div");
      room.className = "merchant-room";
      room.textContent = merchant.room;
      entry.append(room);
    }
    if (merchant.announcement?.length) entry.append(runsEl(merchant.announcement, tapped, "div"));
    if (merchant.said?.length) entry.append(runsEl(merchant.said, tapped, "div"));
    if (merchant.rules?.length) {
      const rules = document.createElement("details");
      rules.className = "merchant-rules";
      rules.dataset.merchant = key;
      rules.open = opened.has(key);
      const summary = document.createElement("summary");
      summary.textContent = "Rules";
      rules.append(summary, runsEl(merchant.rules, tapped, "div"));
      entry.append(rules);
    }
    el.append(entry);
  }
}

const SVG = "http://www.w3.org/2000/svg";

function svgEl(tag, attributes) {
  const el = document.createElementNS(SVG, tag);
  for (const [name, value] of Object.entries(attributes)) el.setAttribute(name, String(value));
  return el;
}

/**
 * The injury doll, as the window's: the body drawn plainly from `doll`
 * (each part's shape, in fractions of its box), a dot on each part that
 * shows a wound or a scar, in its level's colour with its rank; then each
 * such part on a line, as the window's Text style says it.
 */
export function renderInjuries(el, view, doll) {
  el.replaceChildren();
  if (!view || !doll) {
    empty(el, "Injuries unknown");
    return;
  }
  const height = 100;
  const width = doll.aspect * height;
  const at = ([x, y]) => [x * width, y * height];
  const svg = svgEl("svg", {
    viewBox: `0 0 ${width} ${height}`,
    class: "doll",
    role: "img",
    "aria-label": "Injuries",
  });
  const body = "var(--t-body, #6b7480)";
  for (const part of doll.parts) {
    const shape = part.shape;
    let drawn;
    if (shape.kind === "circle") {
      const [cx, cy] = at(shape.c);
      drawn = svgEl("circle", { cx, cy, r: shape.r * height, fill: body });
    } else if (shape.kind === "block") {
      const [x0, y0] = at(shape.min);
      const [x1, y1] = at(shape.max);
      drawn = svgEl("rect", { x: x0, y: y0, width: x1 - x0, height: y1 - y0, rx: 2, fill: body });
    } else if (shape.kind === "line") {
      const [x1, y1] = at(shape.a);
      const [x2, y2] = at(shape.b);
      drawn = svgEl("line", { x1, y1, x2, y2, stroke: body, "stroke-width": shape.w * height });
    } else {
      const [x, y] = at(shape.c);
      drawn = svgEl("text", { x, y, fill: body, class: "doll-letter" });
      drawn.textContent = shape.letter;
    }
    svg.append(drawn);
  }
  const hurt = new Map((view.injuries || []).map((injury) => [injury.id, injury]));
  for (const part of doll.parts) {
    const injury = hurt.get(part.id);
    if (!injury) continue;
    const [cx, cy] = at(part.anchor);
    const dot = svgEl("g", { class: "doll-dot" });
    const title = svgEl("title", {});
    title.textContent = `${part.name}: ${injury.said}`;
    dot.append(
      title,
      svgEl("circle", { cx, cy, r: 4.2, fill: `var(--t-${injury.token})` }),
    );
    const rank = svgEl("text", { x: cx, y: cy, class: "doll-rank" });
    rank.textContent = String(injury.rank);
    dot.append(rank);
    svg.append(dot);
  }
  el.append(svg);
  const list = document.createElement("div");
  list.className = "doll-list";
  if (hurt.size === 0) {
    list.textContent = "No injuries";
  }
  for (const injury of hurt.values()) {
    const line = document.createElement("div");
    line.style.color = `var(--t-${injury.token})`;
    line.textContent = `${injury.name.charAt(0).toUpperCase()}${injury.name.slice(1)}: ${injury.said}`;
    list.append(line);
  }
  el.append(list);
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
        if (slot.countdown_colour) left.style.color = slot.countdown_colour;
        el2.append(left);
      }
      el2.addEventListener("click", () => press(bar.name, slot.id));
      grid.append(el2);
    }
    el.append(title, grid);
  }
}
