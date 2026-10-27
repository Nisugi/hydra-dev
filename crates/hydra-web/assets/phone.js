// The phone's shape of the play page: the story filling the screen, chips
// above it to read one stream at a time, and below it the gauges, the
// hands, the round time bar and the command line; a status drawer from the
// right edge, and a compass floating over the story. In the
// side column's shape the drawer stays open beside the story. The hotbars
// come in from the left edge, and stay open while their buttons are
// pressed.
//
// It draws from the page's state (`play`, kept by app.js) with the same
// module renderers as the wide layout; what the player taps goes back
// through `actions`.

import {
  CONDITIONS,
  LineLog,
  clockOf,
  renderCompass,
  renderConditions,
  renderEffects,
  renderHands,
  renderHotbars,
  renderInjuries,
  renderMerchants,
  renderSpells,
  renderRoom,
  runEl,
  runsEl,
} from "./modules.js";

const COMPASS_KEY = "hydra.compass";
/** Whether the header says the room's name in place of the character's. */
const TITLE_KEY = "hydra.title";
/** Under this many seconds left, an effect pill is critical; under the next, warned. */
const CRITICAL_S = 30;
const WARN_S = 120;
/** The effect lists each pill gathers. */
const GOOD_LISTS = ["Active Spells", "Buffs"];
const BAD_LISTS = ["Debuffs", "Cooldowns"];
/** How long a press holds before the compass lifts to be moved. */
const LIFT_MS = 500;
/** How far a swipe goes before it opens or closes the drawer. */
const SWIPE_PX = 56;
/** How near an edge a swipe must start to open its drawer. */
const EDGE_PX = 24;
/** How often the round time bar drains between the view's updates. */
const TICK_MS = 100;

const $ = (id) => document.getElementById(id);

function stored(key) {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

function store(key, value) {
  try {
    localStorage.setItem(key, value);
  } catch {
    // A private window keeps nothing: the compass goes back to its corner.
  }
}

export class Phone {
  /**
   * `streams`, the streams that get a chip, `[{ id, name }]`, in order;
   * `actions`, what a tap does: `tapped(link)`, `go(direction)` and
   * `press(bar, button)`;
   * `renderGroup(el, name)` draws a group of the phone's buttons, and
   * `effects(title, lists)` opens a sheet of the effects in `lists`.
   */
  constructor(streams, actions) {
    this.streams = streams;
    this.actions = actions;
    this.play = null;
    /** The chip showing: "story", or a stream's id. */
    this.chip = "story";
    this.unread = new Map(streams.map(({ id }) => [id, 0]));
    /** Each clock running: when it ends, and how long it ran from. */
    this.clocks = { rt: null, ct: null };
    this.ticking = null;
    this.story = new LineLog($("story"), actions.tapped, (bottom) => this.#bottom(bottom));
    this.stream = new LineLog($("stream-view"), actions.tapped, (bottom) => this.#bottom(bottom));
    this.#chips();
    this.#drawer();
    this.#compass();
    /** The header says the room's name when true. */
    this.roomTitle = stored(TITLE_KEY) === "room";
    $("who").addEventListener("click", () => {
      this.roomTitle = !this.roomTitle;
      store(TITLE_KEY, this.roomTitle ? "room" : "name");
      this.#title();
    });
  }

  /** The header's name: the character's, or the room's. */
  #title() {
    const room = this.play?.view?.room?.title;
    $("name").textContent = this.roomTitle && room ? room : (this.play?.name ?? "");
  }

  /** The effect pills and the condition badges, from `view`. */
  #status(view) {
    const pills = $("pills");
    pills.replaceChildren();
    const pill = (mark, lists, title, className) => {
      const effects = (view.effects || [])
        .filter((list) => lists.includes(list.list))
        .flatMap((list) => list.effects);
      if (!effects.length) return;
      const soonest = effects
        .map((effect) => effect.left)
        .filter((left) => left != null)
        .reduce((least, left) => (least == null || left < least ? left : least), null);
      const el = document.createElement("button");
      el.type = "button";
      el.className = `pill ${className}`;
      if (soonest != null && soonest < CRITICAL_S) el.classList.add("critical");
      else if (soonest != null && soonest < WARN_S) el.classList.add("warn");
      el.textContent = `${mark} ${effects.length}${soonest == null ? "" : ` · ${clockOf(soonest)}`}`;
      el.title = title;
      el.addEventListener("click", () => this.actions.effects(title, lists));
      pills.append(el);
    };
    // The chips the window's layout places, each as its widget shows it;
    // the two pills the page always had when Hydra sent none.
    if (view.chips?.length) {
      for (const chip of view.chips) {
        if (!chip.shown) continue;
        const el = document.createElement("button");
        el.type = "button";
        el.className = `pill custom ${chip.level}`;
        if (chip.color) el.style.setProperty("--chip", chip.color);
        el.textContent = chip.mark ? `${chip.mark} ${chip.words}` : chip.words;
        el.title = chip.name;
        el.addEventListener("click", () => this.actions.chip(chip));
        pills.append(el);
      }
    } else {
      pill("✦", GOOD_LISTS, "Spells and buffs", "good");
      pill("⚠", BAD_LISTS, "Debuffs and cooldowns", "bad");
    }
    const badges = $("badges");
    badges.replaceChildren();
    for (const id of view.conditions || []) {
      if (id === "standing") continue;
      const [label, level] = CONDITIONS[id] || [id.charAt(0).toUpperCase() + id.slice(1), "info"];
      const badge = document.createElement("span");
      badge.className = `badge-condition condition-${level}`;
      badge.textContent = label.toUpperCase();
      badges.append(badge);
    }
  }

  /**
   * Show `play` from the start: its story, at the newest; the status
   * drawer kept open beside it when `column`.
   */
  show(play, column = false) {
    this.play = play;
    this.column = column;
    document.body.classList.toggle("shape-medium", column);
    if (column) {
      $("veil").hidden = true;
      $("drawer-left").classList.remove("open");
      $("drawer-right").classList.remove("open");
      $("drawer-right").setAttribute("aria-hidden", "false");
    } else if (!this.#isOpen("right")) {
      $("drawer-right").setAttribute("aria-hidden", "true");
    }
    for (const { id } of this.streams) this.unread.set(id, 0);
    this.#choose("story");
    this.view();
  }

  /**
   * The chips are for `streams`, `[{ id, name }]`, in order: one showing
   * that is gone gives way to the story.
   */
  chips(streams) {
    this.streams = streams;
    for (const { id } of streams) {
      if (!this.unread.has(id)) this.unread.set(id, 0);
    }
    $("chips").replaceChildren();
    this.#chips();
    if (this.chip !== "story" && !streams.some(({ id }) => id === this.chip)) this.chip = "story";
    this.#choose(this.chip);
  }

  /**
   * The clock `which` has `seconds` left, as the view says: the bar drains
   * from there in real time until the view says again.
   */
  #clock(which, seconds) {
    if (!seconds) {
      this.clocks[which] = null;
    } else {
      const was = this.clocks[which];
      const ends = Date.now() + seconds * 1000;
      // A clock set longer than it was running from starts over.
      const total = was && seconds <= was.total ? was.total : seconds;
      this.clocks[which] = { ends, total };
    }
    this.#tick();
    const running = this.clocks.rt || this.clocks.ct;
    if (running && !this.ticking) this.ticking = setInterval(() => this.#tick(), TICK_MS);
    if (!running && this.ticking) {
      clearInterval(this.ticking);
      this.ticking = null;
    }
  }

  /** Draw the round time bar as the clocks stand now: cast time first. */
  #tick() {
    const now = Date.now();
    const left = (which) => Math.max(0, (this.clocks[which]?.ends ?? 0) - now);
    const which = left("ct") > 0 ? "ct" : left("rt") > 0 ? "rt" : null;
    const fill = $("rt-fill");
    const chip = $("rt-chip");
    if (!which) {
      fill.style.width = "0";
      chip.hidden = true;
      return;
    }
    const ms = left(which);
    fill.className = `rt-fill ${which}`;
    fill.style.width = `${(100 * ms) / (this.clocks[which].total * 1000)}%`;
    chip.className = `rt-chip ${which}`;
    chip.textContent = `${which.toUpperCase()} ${Math.ceil(ms / 1000)}`;
    chip.hidden = false;
  }

  /** The story's lines changed. */
  lines() {
    if (this.chip === "story") this.story.update(this.play.lines);
  }

  /** `count` new lines came on stream `id`. */
  streamed(id, count) {
    if (this.chip === id) {
      this.stream.update(this.play.streams.get(id));
      return;
    }
    this.unread.set(id, this.unread.get(id) + count);
    this.#badges();
  }

  /** The view changed: everything beside the story. */
  view() {
    const view = this.play?.view;
    if (!view) return;
    const { tapped, go } = this.actions;
    $("state").textContent = view.state;
    $("state").style.color = `var(--t-${view.state_token})`;
    $("vitals").replaceWith(Object.assign(gauges(view.vitals), { id: "vitals" }));
    this.#clock("rt", view.roundtime);
    this.#clock("ct", view.casttime);
    this.#title();
    this.#status(view);
    const hands = $("hands");
    hands.replaceChildren();
    for (const [label, held] of [["L", view.left], ["R", view.right]]) {
      const hand = document.createElement("span");
      hand.className = "hand";
      hand.append(`${label}: `);
      if (held) hand.append(runsEl(held, tapped));
      else hand.append("?");
      hands.append(hand);
    }
    const compass = $("compass");
    compass.hidden = !view.room.exits?.length;
    renderCompass(compass, view.room.exits, (direction) => {
      if (!this.lifted) go(direction);
    });
    if (this.column || this.#isOpen("left") || this.#isOpen("right")) this.#drawPanels();
  }

  /** The character's hotbars changed. */
  hotbars() {
    renderHotbars($("tray-bars"), this.play?.hotbars, this.actions.press);
  }

  /**
   * A panel for each group of the phone's buttons, by its name: one made
   * for a group new, one taken away for a group gone.
   */
  groups(names) {
    const shelf = $("panel-shelf");
    const have = new Map(
      [...document.querySelectorAll('[data-part^="group:"]')].map((part) => [part.dataset.part, part]),
    );
    for (const name of names) {
      const id = `group:${name}`;
      if (have.delete(id)) continue;
      const part = document.createElement("section");
      part.dataset.part = id;
      const title = document.createElement("h2");
      title.textContent = name;
      const grid = document.createElement("div");
      grid.className = "group-grid";
      grid.dataset.group = name;
      part.append(title, grid);
      shelf.append(part);
    }
    for (const part of have.values()) part.remove();
  }

  /** Open the drawer on `side`. */
  open(side) {
    this.#open(side);
  }

  /**
   * Each panel in the drawer its side says, in `panels`' order; a hidden
   * one back on the shelf.
   */
  arrange(panels) {
    for (const { id, side } of panels) {
      const part = $("panel-shelf").querySelector(`[data-part="${id}"]`)
        ?? document.querySelector(`.drawer [data-part="${id}"]`);
      if (!part) continue;
      const into = side === "hidden" ? $("panel-shelf") : $(`drawer-${side}`);
      into.append(part);
    }
    this.#drawPanels();
  }

  /** The log showing now. */
  log() {
    return this.chip === "story" ? this.story : this.stream;
  }

  #bottom(atBottom) {
    $("bottom").hidden = atBottom;
  }

  // ---- Chips: the story, or one stream. ----

  #chips() {
    const chips = $("chips");
    const chip = (id, label) => {
      const el = document.createElement("button");
      el.type = "button";
      el.className = "chip";
      el.dataset.chip = id;
      el.textContent = label;
      const badge = document.createElement("span");
      badge.className = "badge";
      badge.hidden = true;
      el.append(badge);
      el.addEventListener("click", () => this.#choose(id));
      chips.append(el);
    };
    chip("story", "Story");
    for (const { id, name } of this.streams) chip(id, name);
  }

  #choose(id) {
    this.chip = id;
    if (id !== "story") this.unread.set(id, 0);
    for (const el of $("chips").children) {
      el.setAttribute("aria-pressed", String(el.dataset.chip === id));
    }
    $("story").hidden = id !== "story";
    $("stream-view").hidden = id === "story";
    if (this.play) {
      if (id === "story") this.story.fill(this.play.lines);
      else this.stream.fill(this.play.streams.get(id));
    }
    this.#badges();
  }

  #badges() {
    for (const el of $("chips").children) {
      const count = this.unread.get(el.dataset.chip) || 0;
      const badge = el.querySelector(".badge");
      badge.hidden = count === 0;
      badge.textContent = count > 99 ? "99+" : String(count);
    }
  }

  // ---- The drawers, one from each edge. ----

  #isOpen(side) {
    return $(`drawer-${side}`).classList.contains("open");
  }

  /** Open the drawer on `side`, the other closed: one at a time. */
  #open(side) {
    this.#close(side === "left" ? "right" : "left");
    const drawer = $(`drawer-${side}`);
    drawer.classList.add("open");
    drawer.setAttribute("aria-hidden", "false");
    $("veil").hidden = false;
    this.#drawPanels();
  }

  #close(side) {
    const drawer = $(`drawer-${side}`);
    drawer.classList.remove("open");
    // The side column keeps the right drawer in view.
    if (!(this.column && side === "right")) drawer.setAttribute("aria-hidden", "true");
    const other = side === "left" ? "right" : "left";
    if (!this.#isOpen(other)) $("veil").hidden = true;
  }

  /** Every panel drawn, wherever it is: a drawer opened, or the view changed. */
  #drawPanels() {
    const view = this.play?.view;
    const { tapped, go } = this.actions;
    this.hotbars();
    renderRoom($("drawer-room"), view?.room, { tapped, go });
    renderTargets($("drawer-targets"), view?.targets, tapped);
    who($("drawer-players"), view?.room?.players, "Nobody else here", tapped);
    renderHands($("drawer-hands"), view, tapped);
    renderConditions($("drawer-conditions"), view);
    renderEffects(
      $("drawer-spells"),
      view,
      ["Active Spells", "Buffs", "Debuffs"],
      "No active spells",
    );
    renderEffects($("drawer-cooldowns"), view, ["Cooldowns"], "No cooldowns");
    renderInjuries($("drawer-injuries"), view, this.play?.doll);
    renderSpells($("drawer-known-spells"), view, tapped);
    renderMerchants($("drawer-eg-merchants"), view, tapped);
    for (const grid of document.querySelectorAll(".group-grid")) {
      this.actions.renderGroup(grid, grid.dataset.group);
    }
  }

  #drawer() {
    for (const side of ["left", "right"]) {
      $(`${side}-open`).addEventListener("click", () => this.#open(side));
      $(`${side}-close`).addEventListener("click", () => this.#close(side));
    }
    $("veil").addEventListener("click", () => {
      this.#close("left");
      this.#close("right");
    });
    // A swipe in from an edge opens its drawer; a swipe back the way it
    // came closes it.
    let swipe = null;
    const play = $("play");
    play.addEventListener("touchstart", (event) => {
      const touch = event.touches[0];
      if (event.target.closest("#compass, #puck, #floating-layer")) return;
      const right = !this.column && touch.clientX > window.innerWidth - EDGE_PX;
      const left = touch.clientX < EDGE_PX;
      if (this.#isOpen("left") || this.#isOpen("right") || right || left) {
        swipe = { x: touch.clientX, y: touch.clientY, right, left };
      }
    }, { passive: true });
    play.addEventListener("touchmove", (event) => {
      if (!swipe) return;
      const touch = event.touches[0];
      const dx = touch.clientX - swipe.x;
      if (Math.abs(touch.clientY - swipe.y) > Math.abs(dx)) return;
      let done = true;
      if (this.#isOpen("left") && dx < -SWIPE_PX) this.#close("left");
      else if (this.#isOpen("right") && !this.column && dx > SWIPE_PX) this.#close("right");
      else if (swipe.right && !this.#isOpen("right") && dx < -SWIPE_PX) this.#open("right");
      else if (swipe.left && !this.#isOpen("left") && dx > SWIPE_PX) this.#open("left");
      else done = false;
      if (done) swipe = null;
    }, { passive: true });
    play.addEventListener("touchend", () => {
      swipe = null;
    });
  }

  // ---- The floating compass: a tap goes; a long press lifts it. ----

  #compass() {
    const compass = $("compass");
    const wrap = $("story-wrap");
    const place = (x, y) => {
      compass.style.left = `${x * 100}%`;
      compass.style.top = `${y * 100}%`;
      compass.style.right = "auto";
      compass.style.bottom = "auto";
    };
    try {
      const kept = JSON.parse(stored(COMPASS_KEY) || "null");
      if (kept && Number.isFinite(kept.x) && Number.isFinite(kept.y)) place(kept.x, kept.y);
    } catch {
      // A position that does not read: the compass stays in its corner.
    }
    let hold = null;
    this.lifted = false;
    compass.addEventListener("pointerdown", (event) => {
      this.lifted = false;
      hold = setTimeout(() => {
        this.lifted = true;
        compass.classList.add("lifted");
        compass.setPointerCapture?.(event.pointerId);
      }, LIFT_MS);
    });
    compass.addEventListener("pointermove", (event) => {
      if (!this.lifted) return;
      event.preventDefault();
      const area = wrap.getBoundingClientRect();
      const half = compass.offsetWidth / 2;
      const x = Math.min(Math.max(event.clientX, area.left + half), area.right - half);
      const y = Math.min(Math.max(event.clientY, area.top + half), area.bottom - half);
      place(
        (x - area.left - half) / area.width,
        (y - area.top - half) / area.height,
      );
    });
    const drop = () => {
      clearTimeout(hold);
      if (!this.lifted) return;
      compass.classList.remove("lifted");
      const area = wrap.getBoundingClientRect();
      const box = compass.getBoundingClientRect();
      store(
        COMPASS_KEY,
        JSON.stringify({
          x: (box.left - area.left) / area.width,
          y: (box.top - area.top) / area.height,
        }),
      );
      // The click that ends the drag goes nowhere.
      setTimeout(() => {
        this.lifted = false;
      }, 0);
    };
    compass.addEventListener("pointerup", drop);
    compass.addEventListener("pointercancel", drop);
    compass.addEventListener("contextmenu", (event) => event.preventDefault());
  }
}

/**
 * `who`, the creatures or players in the room, each a link, into `el`;
 * `none` said with nobody.
 */
/**
 * The Targets panel: each target on a line as the window's Targets widget
 * shows it, with the look that widget was given. The name (whole, without
 * its article, the noun, or the noun once the line is full), the statuses
 * (each in its colour) and the health percent, in the order chosen; a bar
 * under it as tall as chosen, coloured from each percent up.
 */
function renderTargets(el, targets, tapped) {
  el.replaceChildren();
  const look = targets?.look ?? {};
  if (!targets?.known) {
    el.append(mutedLine("Targets unknown"));
    return;
  }
  if (!targets.targets.length) el.append(mutedLine("No targets"));
  const order = look.order ?? ["name", "statuses", "health"];
  for (const target of targets.targets) {
    const row = document.createElement("div");
    row.className = "who-row target-row";
    // Cut at the edge unless the look says wrap, the statuses that matter
    // first; the fitted name needs the one row too.
    if (look.name === "fit" || !look.wrap) row.classList.add("nowrap");
    for (const part of order) {
      if (part === "name") {
        // The targeted one is known by its colour alone: a mark before it
        // would push its name over.
        const name = runEl({ ...target.name, text: targetName(target, look.name) }, tapped);
        name.className += " target-name";
        if (target.hint) name.title = target.hint;
        row.append(name);
      } else if (part === "statuses" && target.statuses.length) {
        const said = document.createElement("span");
        said.className = "target-statuses";
        target.statuses.forEach((status, at) => {
          if (at > 0) said.append(", ");
          said.append(runEl(status, tapped));
        });
        row.append(said);
      } else if (part === "health" && look.percent !== false && target.health != null) {
        const percent = document.createElement("span");
        percent.className = "muted";
        percent.textContent = `${target.health}%`;
        row.append(percent);
      }
    }
    el.append(row);
    // The whole name while it has room: the noun once the line overflows.
    if (look.name === "fit" && row.scrollWidth > row.clientWidth) {
      row.querySelector(".target-name").textContent = target.noun;
    }
    if (look.bar !== false && target.health != null) {
      const bar = document.createElement("div");
      bar.className = "target-bar";
      bar.style.height = `${look.height ?? 6}px`;
      const fill = document.createElement("div");
      fill.className = "target-fill";
      fill.style.width = `${target.health}%`;
      fill.style.background = healthColor(look, target.health);
      bar.append(fill);
      el.append(bar);
    }
  }
  if (look.arms && targets.arms > 0) {
    el.append(mutedLine(`${targets.arms} ${targets.arms === 1 ? "appendage" : "appendages"}`));
  }
}

/** A target's name as the look says it: whole until the line is measured. */
function targetName(target, how) {
  if (how === "bare") return target.bare;
  if (how === "noun") return target.noun;
  return target.name.text;
}

/**
 * The bar's colour at `percent` left: the look's thresholds from each
 * percent up; with none, the theme's health colour above half, warning to
 * a quarter, wound below.
 */
function healthColor(look, percent) {
  const thresholds = look.thresholds ?? [];
  const reached = [...thresholds].reverse().find((threshold) => threshold.from <= percent);
  if (reached) {
    const [r, g, b] = reached.color;
    return `rgb(${r}, ${g}, ${b})`;
  }
  if (thresholds.length || percent > 50) return "var(--t-health)";
  if (percent > 25) return "var(--t-warning)";
  return "var(--t-wrong)";
}

/** A faint line of words. */
function mutedLine(words) {
  const said = document.createElement("p");
  said.className = "muted small";
  said.textContent = words;
  return said;
}

function who(el, who, none, tapped) {
  el.replaceChildren();
  if (!who?.length) {
    const said = document.createElement("p");
    said.className = "muted small";
    said.textContent = none;
    el.append(said);
    return;
  }
  for (const one of who) {
    const row = document.createElement("div");
    row.className = "who-row";
    // Each one is a single run: its name, linked.
    row.append(runEl(one, tapped));
    el.append(row);
  }
}

/** The four gauges, as the phone's strip shows them. */
export function gauges(vitals) {
  const el = document.createElement("div");
  el.className = "vitals";
  for (const gauge of vitals) {
    const box = document.createElement("div");
    box.className = "gauge";
    const fill = document.createElement("div");
    fill.className = "fill";
    fill.style.background = `var(--t-${gauge.token})`;
    fill.style.width = `${gauge.percent ?? 0}%`;
    const label = document.createElement("div");
    label.className = "label";
    label.textContent =
      gauge.current != null && gauge.max != null
        ? `${gauge.label} ${gauge.current}/${gauge.max}`
        : gauge.percent != null
          ? `${gauge.label} ${gauge.percent}%`
          : `${gauge.label} ?`;
    box.append(fill, label);
    el.append(box);
  }
  return el;
}
