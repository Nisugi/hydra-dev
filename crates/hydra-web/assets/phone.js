// The phone's shape of the play page: the story filling the screen, the
// gauges and hands above it, chips to read one stream at a time, a status
// drawer from the right edge, and a compass floating over the story. In the
// side column's shape the drawer stays open beside the story. The hotbars
// come in from the left edge, and stay open while their buttons are
// pressed.
//
// It draws from the page's state (`play`, kept by app.js) with the same
// module renderers as the workspace; what the player taps goes back
// through `actions`.

import {
  LineLog,
  renderCompass,
  renderConditions,
  renderEffects,
  renderHands,
  renderHotbars,
  renderInjuries,
  renderSpells,
  renderRoom,
  runsEl,
} from "./modules.js";

const COMPASS_KEY = "hydra.compass";
/** How long a press holds before the compass lifts to be moved. */
const LIFT_MS = 500;
/** How far a swipe goes before it opens or closes the drawer. */
const SWIPE_PX = 56;
/** How near the right edge a swipe must start to open the drawer. */
const EDGE_PX = 24;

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
   * `streams`, the ids of the streams that get a chip; `actions`, what a
   * tap does: `tapped(link)`, `go(direction)` and `press(bar, button)`.
   */
  constructor(streams, actions) {
    this.streams = streams;
    this.actions = actions;
    this.play = null;
    /** The chip showing: "story", or a stream's id. */
    this.chip = "story";
    this.unread = new Map(streams.map((id) => [id, 0]));
    this.story = new LineLog($("story"), actions.tapped, (bottom) => this.#bottom(bottom));
    this.stream = new LineLog($("stream-view"), actions.tapped, (bottom) => this.#bottom(bottom));
    this.#chips();
    this.#drawer();
    this.#compass();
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
      $("drawer").classList.remove("open");
      $("drawer").setAttribute("aria-hidden", "false");
    } else if (!this.#drawerOpen()) {
      $("drawer").setAttribute("aria-hidden", "true");
    }
    for (const id of this.streams) this.unread.set(id, 0);
    this.#choose("story");
    this.view();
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
    const clocks = $("clocks");
    clocks.replaceChildren();
    for (const [label, seconds, className] of [
      ["RT", view.roundtime, "rt"],
      ["CT", view.casttime, "ct"],
    ]) {
      if (!seconds) continue;
      const clock = document.createElement("span");
      clock.className = className;
      clock.textContent = `${label} ${seconds}`;
      clocks.append(clock);
    }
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
    if (this.column || this.#drawerOpen()) this.#drawStatus();
  }

  /** The character's hotbars changed. */
  hotbars() {
    renderHotbars($("tray-bars"), this.play?.hotbars, this.actions.press);
  }

  #trayOpen() {
    return $("tray").classList.contains("open");
  }

  #openTray() {
    this.#close();
    $("tray").classList.add("open");
    $("tray").setAttribute("aria-hidden", "false");
    $("veil").hidden = false;
    this.hotbars();
  }

  #closeTray() {
    $("tray").classList.remove("open");
    $("tray").setAttribute("aria-hidden", "true");
    if (!this.#drawerOpen()) $("veil").hidden = true;
  }

  /** The drawer's sections in `sections`' order, each shown or not. */
  arrange(sections) {
    const drawer = $("drawer");
    for (const { id, shown } of sections) {
      const part = drawer.querySelector(`[data-part="${id}"]`);
      if (!part) continue;
      part.hidden = !shown;
      drawer.append(part);
    }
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
    for (const id of this.streams) chip(id, id.charAt(0).toUpperCase() + id.slice(1));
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

  // ---- The status drawer, from the right edge. ----

  #drawerOpen() {
    return $("drawer").classList.contains("open");
  }

  #open() {
    this.#closeTray();
    $("drawer").classList.add("open");
    $("drawer").setAttribute("aria-hidden", "false");
    $("veil").hidden = false;
    this.#drawStatus();
  }

  #close() {
    $("drawer").classList.remove("open");
    if (!this.column) $("drawer").setAttribute("aria-hidden", "true");
    if (!this.#trayOpen()) $("veil").hidden = true;
  }

  #drawStatus() {
    const view = this.play?.view;
    const { tapped, go } = this.actions;
    renderRoom($("drawer-room"), view?.room, { tapped, go });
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
  }

  #drawer() {
    $("status-open").addEventListener("click", () => this.#open());
    $("drawer-close").addEventListener("click", () => this.#close());
    $("veil").addEventListener("click", () => {
      this.#close();
      this.#closeTray();
    });
    $("tray-open").addEventListener("click", () => this.#openTray());
    $("tray-close").addEventListener("click", () => this.#closeTray());
    // A swipe in from the right edge opens the drawer, from the left edge
    // the hotbars; a swipe back the way it came closes either.
    let swipe = null;
    const play = $("play");
    play.addEventListener("touchstart", (event) => {
      const touch = event.touches[0];
      if (event.target.closest("#compass, #puck")) return;
      const right = !this.column && touch.clientX > window.innerWidth - EDGE_PX;
      const left = touch.clientX < EDGE_PX;
      if (this.#drawerOpen() || this.#trayOpen() || right || left) {
        swipe = { x: touch.clientX, y: touch.clientY, right, left };
      }
    }, { passive: true });
    play.addEventListener("touchmove", (event) => {
      if (!swipe) return;
      const touch = event.touches[0];
      const dx = touch.clientX - swipe.x;
      if (Math.abs(touch.clientY - swipe.y) > Math.abs(dx)) return;
      let done = true;
      if (this.#trayOpen() && dx < -SWIPE_PX) this.#closeTray();
      else if (this.#drawerOpen() && !this.column && dx > SWIPE_PX) this.#close();
      else if (swipe.right && !this.#drawerOpen() && dx < -SWIPE_PX) this.#open();
      else if (swipe.left && !this.#trayOpen() && dx > SWIPE_PX) this.#openTray();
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
