// The page's own settings: its shape, its text size and the theme it
// wears, kept in this browser; and how its page is laid out (`ui`), kept as
// the phone's own with its buttons (`store.js`): which drawer each panel is
// in, left or right or hidden, in what order, and the rail above the input.
// Each is applied at once.

import { changedAt, read, where, write } from "./store.js";

const KEYS = {
  shape: "hydra.shape",
  text: "hydra.text",
  theme: "hydra.theme",
  /** The panels, as the page kept them in this browser before `ui`. */
  panels: "hydra.panels",
  /** The right drawer's sections, as the page kept them before the panels. */
  drawer: "hydra.drawer",
};

/** The panels, each in the drawer it starts in: `[id, label, side]`. */
export const PANELS = [
  ["hotbars", "Hotbars", "left"],
  ["room", "Room", "right"],
  ["targets", "Targets", "right"],
  ["players", "Players", "right"],
  ["hands", "Hands", "right"],
  ["conditions", "Conditions", "right"],
  ["spells", "Active spells", "right"],
  ["cooldowns", "Cooldowns", "right"],
  ["injuries", "Injuries", "right"],
  ["known-spells", "Known spells", "right"],
  // Seasonal: hidden until the player puts it in a drawer.
  ["eg-merchants", "Ebon Gate merchants", "hidden"],
  ["inventory", "Inventory", "right"],
  ["tasks", "Tasks", "right"],
  ["trainer", "Skill trainer", "right"],
  ["notes", "Notes", "right"],
];

/** Where a panel can be. */
export const SIDES = [
  ["left", "Left"],
  ["right", "Right"],
  ["hidden", "Hidden"],
];

/** The id of a group of the phone's buttons' panel. */
export function groupPanel(name) {
  return `group:${name}`;
}

/** What can be made more or less see-through, and how much it is at first. */
export const OPACITY = [
  ["drawer", "Drawers", 93],
  ["float", "Floating buttons", 82],
  ["sheet", "Sheets", 100],
  ["puck", "The wheel's puck", 35],
];

/** What can be hidden. */
export const HIDE = [
  ["vitals", "The gauges"],
  ["hands", "The hands"],
  ["rt", "The round time bar"],
  ["chips", "The stream chips"],
  ["compass", "The compass"],
  ["puck", "The wheel's puck"],
  ["pills", "The effect pills and badges"],
];

/** The streams that start with a chip, out of the story. */
const FIRST_CHIPS = ["thoughts", "familiar"];

/** What `ui` holds when nothing is kept. */
function firstUi() {
  return {
    version: 1,
    panels: [],
    streams: [],
    rail: { shown: false, group: null },
    wheel: { host_first: true },
    opacity: Object.fromEntries(OPACITY.map(([id, , first]) => [id, first])),
    hide: Object.fromEntries(HIDE.map(([id]) => [id, false])),
  };
}

/**
 * How the page is laid out, as kept: the panels placed, and the rail. With
 * nothing kept as `ui`, the panels this browser kept before there was one.
 */
export function ui() {
  const kept = read("ui");
  const first = firstUi();
  if (!kept || typeof kept !== "object") {
    first.panels = keptPanels();
    return first;
  }
  return {
    version: 1,
    panels: Array.isArray(kept.panels) ? kept.panels : [],
    streams: Array.isArray(kept.streams) ? kept.streams : [],
    rail: {
      shown: kept.rail?.shown === true,
      group: typeof kept.rail?.group === "string" ? kept.rail.group : null,
    },
    wheel: { host_first: kept.wheel?.host_first !== false },
    opacity: Object.fromEntries(
      OPACITY.map(([id, , first]) => {
        const value = Number(kept.opacity?.[id]);
        return [id, Number.isFinite(value) ? Math.min(100, Math.max(20, Math.round(value))) : first];
      }),
    ),
    hide: Object.fromEntries(HIDE.map(([id]) => [id, kept.hide?.[id] === true])),
  };
}

/** Wear the looks `ui` says: how see-through each thing is, what is hidden. */
export function wearUi() {
  const { opacity, hide } = ui();
  const root = document.documentElement.style;
  for (const [id] of OPACITY) root.setProperty(`--${id}-alpha`, `${opacity[id]}%`);
  for (const [id] of HIDE) document.body.classList.toggle(`hide-${id}`, hide[id]);
}

/** Keep `patch` over what `ui` holds. */
export function keepUi(patch) {
  write("ui", { ...ui(), ...patch });
}

/** The panels this browser kept before `ui`: by side, or the old sections. */
function keptPanels() {
  const placed = readKey(KEYS.panels);
  if (Array.isArray(placed)) return placed;
  const sections = readKey(KEYS.drawer);
  return Array.isArray(sections)
    ? sections.map((entry) => ({ id: entry?.id, side: entry?.shown === false ? "hidden" : "right" }))
    : [];
}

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
    if (value === null) localStorage.removeItem(key);
    else localStorage.setItem(key, value);
  } catch {
    // A private window keeps nothing: the setting holds for this visit.
  }
}

/** The text size the page starts at: 80 in the app, whose phone screen
 * reads the page's own size large, and 100 elsewhere. */
export function textSizeDefault() {
  return where() === "app" ? 80 : 100;
}

/** The text size, in percent of the page's own; unset, 80 in the app,
 * whose phone screen reads the page's own size large, and 100 elsewhere. */
export function textSize() {
  const size = Number(stored(KEYS.text));
  if (Number.isFinite(size) && size >= 50 && size <= 200) return size;
  return textSizeDefault();
}

/** The text size worn: the wide layout's scale and the story's size. */
export function wearTextSize(size = textSize()) {
  const root = document.documentElement.style;
  root.setProperty("--font-scale", `${size}%`);
  root.setProperty("--story-size", `${(15 * size) / 100}px`);
}

/** The theme this device wears; none, the window's. */
export function chosenTheme() {
  return stored(KEYS.theme);
}

/**
 * Every panel with its side, in order within each side, `groups` being
 * the names of the phone's button groups, each a panel too: as kept, a
 * panel unknown dropped and one new put where it starts, a group's on the
 * left.
 */
export function panels(groups = []) {
  const known = new Map(PANELS.map(([id, , side]) => [id, side]));
  for (const name of groups) known.set(groupPanel(name), "left");
  const sides = new Set(SIDES.map(([id]) => id));
  const placed = ui()
    .panels.filter((entry) => known.has(entry?.id) && sides.has(entry?.side))
    .map((entry) => ({ id: entry.id, side: entry.side }));
  for (const [id, side] of known) {
    if (!placed.some((entry) => entry.id === id)) placed.push({ id, side });
  }
  return placed;
}

/**
 * Every stream `known` (`[{ id, name }]`, as Hydra lists them) with
 * whether it has a chip and whether its lines stay in the story, in the
 * chips' order: as kept, a stream unknown dropped, one new as it starts.
 */
export function streams(known) {
  const names = new Map(known.map(({ id, name }) => [id, name]));
  const placed = ui()
    .streams.filter((entry) => names.has(entry?.id))
    .map((entry) => ({ id: entry.id, chip: entry.chip === true, story: entry.story !== false }));
  for (const { id } of known) {
    if (placed.some((entry) => entry.id === id)) continue;
    const chip = FIRST_CHIPS.includes(id);
    placed.push({ id, chip, story: !chip });
  }
  return placed.map((entry) => ({ ...entry, name: names.get(entry.id) }));
}

/** What a panel is called: a group's panel, its name. */
export function panelLabel(id) {
  const known = PANELS.find(([each]) => each === id);
  if (known) return known[1];
  return id.startsWith("group:") ? id.slice("group:".length) : id;
}

function readKey(key) {
  try {
    return JSON.parse(stored(key) || "null");
  } catch {
    return null;
  }
}

/**
 * The settings panel. `shapes`, the shapes to choose from, `[id, label]`;
 * `actions`: `shape()` the shape chosen now, `roomy()` whether the screen
 * fits every shape, `reshape()` after the shape changed, `wear(name)` the
 * theme chosen, `arrange(panels)` where the panels are changed,
 * `synced()` what this computer keeps of the phone's own, by kind, and
 * `sync(kind, direction)` copies one `to` or `from` this computer;
 * `groups()` the names of the phone's button groups, `addButton()` opens
 * the editor for a new one, `rail()` the rail changed, `known()` the
 * streams Hydra lists and `restream()` the streams' setting changed, `wheel()` which wheel to show changed, `editWheel()` opens the
 * phone's wheel's editor.
 */
export class Settings {
  constructor(shapes, actions) {
    this.shapes = shapes;
    this.actions = actions;
    this.themes = [];
    $("settings-close").addEventListener("click", () => this.close());
    $("set-text").addEventListener("input", () => {
      const size = Number($("set-text").value);
      store(KEYS.text, size === textSizeDefault() ? null : String(size));
      wearTextSize(size);
      $("set-text-value").textContent = `${size}%`;
    });
    $("set-theme").addEventListener("change", () => {
      const name = $("set-theme").value || null;
      store(KEYS.theme, name);
      actions.wear(name);
    });
  }

  /** The themes Hydra has, to choose from. */
  setThemes(names) {
    this.themes = names;
    if (!$("settings").hidden) this.#drawTheme();
  }

  open() {
    this.#drawShape();
    const size = textSize();
    $("set-text").value = String(size);
    $("set-text-value").textContent = `${size}%`;
    this.#drawTheme();
    this.#drawPanels();
    this.#drawStreams();
    this.#drawRail();
    this.#drawWheel();
    this.#drawLooks();
    this.#drawSync();
    $("settings").hidden = false;
  }

  close() {
    $("settings").hidden = true;
  }

  #drawShape() {
    // The wide shape was once kept by another name.
    const kept = stored(KEYS.shape);
    const chosen = (kept === "workspace" ? "wide" : kept) || "auto";
    const roomy = this.actions.roomy();
    const el = $("set-shape");
    el.replaceChildren();
    for (const [id, label] of this.shapes) {
      const choice = document.createElement("button");
      choice.type = "button";
      choice.className = "entry";
      choice.setAttribute("aria-pressed", String(id === chosen));
      const narrow = !roomy && (id === "medium" || id === "wide");
      choice.disabled = narrow;
      choice.textContent = `${id === chosen ? "✓ " : ""}${label}${narrow ? " — needs a wider screen" : ""}`;
      choice.addEventListener("click", () => {
        store(KEYS.shape, id === "auto" ? null : id);
        this.actions.reshape();
        this.#drawShape();
      });
      el.append(choice);
    }
  }

  #drawTheme() {
    const select = $("set-theme");
    select.replaceChildren();
    const option = (value, label) => {
      const el = document.createElement("option");
      el.value = value;
      el.textContent = label;
      select.append(el);
    };
    option("", "As the window wears");
    for (const name of this.themes) option(name, name);
    select.value = chosenTheme() || "";
  }

  #drawStreams() {
    const el = $("set-streams");
    el.replaceChildren();
    const known = this.actions.known();
    if (!known.length) {
      const said = document.createElement("p");
      said.className = "muted small";
      said.textContent = "The streams are listed once a character is shown.";
      el.append(said);
      return;
    }
    const placed = streams(known);
    const keep = (next) => {
      keepUi({ streams: next.map(({ id, chip, story }) => ({ id, chip, story })) });
      this.actions.restream();
      this.#drawStreams();
    };
    placed.forEach((stream, at) => {
      const row = document.createElement("div");
      row.className = "set-row set-stream";
      const name = document.createElement("span");
      name.className = "set-panel-name";
      name.textContent = stream.name;
      const check = (text, key) => {
        const label = document.createElement("label");
        label.className = "set-check";
        const box = document.createElement("input");
        box.type = "checkbox";
        box.checked = stream[key];
        box.addEventListener("change", () => {
          const next = placed.map((entry) => ({ ...entry }));
          next[at][key] = box.checked;
          keep(next);
        });
        label.append(box, ` ${text}`);
        return label;
      };
      // Up and down among the chips.
      const beside = (by) => {
        let other = at + by;
        while (other >= 0 && other < placed.length && !placed[other].chip) other += by;
        return other >= 0 && other < placed.length ? other : null;
      };
      const move = (text, by) => {
        const button = document.createElement("button");
        button.type = "button";
        button.className = "ghost";
        button.textContent = text;
        const other = stream.chip ? beside(by) : null;
        button.disabled = other === null;
        button.setAttribute("aria-label", `${stream.name} ${by < 0 ? "earlier" : "later"}`);
        button.addEventListener("click", () => {
          const next = placed.map((entry) => ({ ...entry }));
          [next[at], next[other]] = [next[other], next[at]];
          keep(next);
        });
        return button;
      };
      row.append(name, check("Chip", "chip"), check("In the story", "story"), move("▲", -1), move("▼", 1));
      el.append(row);
    });
  }

  #drawRail() {
    const el = $("set-rail");
    el.replaceChildren();
    const { rail } = ui();
    const groups = this.actions.groups();
    const keep = (next) => {
      keepUi({ rail: { ...rail, ...next } });
      this.actions.rail();
      this.#drawRail();
    };
    const add = document.createElement("button");
    add.type = "button";
    add.className = "entry";
    add.textContent = "Add a button…";
    add.addEventListener("click", () => {
      this.close();
      this.actions.addButton();
    });
    el.append(add);
    const row = document.createElement("div");
    row.className = "set-row";
    const label = document.createElement("label");
    const box = document.createElement("input");
    box.type = "checkbox";
    box.checked = rail.shown;
    box.addEventListener("change", () => keep({ shown: box.checked }));
    label.append(box, " A rail of buttons above the input");
    row.append(label);
    el.append(row);
    if (!groups.length) return;
    const select = document.createElement("select");
    select.setAttribute("aria-label", "The group the rail shows");
    for (const name of groups) {
      const option = document.createElement("option");
      option.value = name;
      option.textContent = name;
      select.append(option);
    }
    select.value = groups.includes(rail.group) ? rail.group : groups[0];
    select.addEventListener("change", () => keep({ group: select.value }));
    el.append(select);
  }

  #drawWheel() {
    const el = $("set-wheel");
    el.replaceChildren();
    const { wheel } = ui();
    const row = document.createElement("div");
    row.className = "set-row";
    const label = document.createElement("label");
    const box = document.createElement("input");
    box.type = "checkbox";
    box.checked = wheel.host_first;
    box.addEventListener("change", () => {
      keepUi({ wheel: { host_first: box.checked } });
      this.actions.wheel();
    });
    label.append(box, " Use this Hydra's wheel when it has one");
    row.append(label);
    el.append(row);
    const edit = document.createElement("button");
    edit.type = "button";
    edit.className = "entry";
    edit.textContent = "Edit the phone's wheel…";
    edit.addEventListener("click", () => {
      this.close();
      this.actions.editWheel();
    });
    el.append(edit);
  }

  /** The computer's copies changed: the Sync section drawn again, if open. */
  resync() {
    if (!$("settings").hidden) this.#drawSync();
  }

  #drawSync() {
    const el = $("set-sync");
    el.replaceChildren();
    const kept = this.actions.synced();
    if (!kept) {
      const said = document.createElement("p");
      said.className = "muted small";
      said.textContent = "Shown once a character is attached.";
      el.append(said);
      return;
    }
    const when = (seconds) => {
      if (!seconds) return "never";
      const ago = Math.max(0, Math.floor(Date.now() / 1000) - seconds);
      if (ago < 60) return "just now";
      if (ago < 3600) return `${Math.floor(ago / 60)} min ago`;
      if (ago < 86400) return `${Math.floor(ago / 3600)} h ago`;
      return new Date(seconds * 1000).toLocaleDateString();
    };
    for (const [kind, name, note] of [
      ["buttons", "Buttons", ""],
      ["wheel", "Wheel", ""],
      ["ui", "Layout", ""],
      ["highlights", "Triggers", "To this computer: each kept by name, the rest added, none taken away."],
    ]) {
      const row = document.createElement("div");
      row.className = "set-sync-row";
      const head = document.createElement("div");
      head.className = "set-sync-head";
      const title = document.createElement("strong");
      title.textContent = name;
      const times = document.createElement("span");
      times.className = "muted small";
      const here = changedAt(kind);
      const there = kept[kind]?.changed ?? 0;
      times.textContent = `This phone: ${when(here)} · This computer: ${when(there)}`;
      head.append(title, times);
      if (note) {
        const said = document.createElement("span");
        said.className = "muted small";
        said.textContent = note;
        head.append(said);
      }
      const buttons = document.createElement("div");
      buttons.className = "set-sync-buttons";
      const copy = (text, direction, disabled) => {
        const button = document.createElement("button");
        button.type = "button";
        button.textContent = text;
        button.disabled = disabled;
        button.addEventListener("click", () => this.actions.sync(kind, direction));
        buttons.append(button);
      };
      copy("Copy to this computer", "to", !here && kind === "highlights");
      copy("Copy from this computer", "from", !kept[kind]?.text);
      row.append(head, buttons);
      el.append(row);
    }
  }

  #drawLooks() {
    const el = $("set-looks");
    el.replaceChildren();
    const { opacity, hide } = ui();
    for (const [id, name] of OPACITY) {
      const row = document.createElement("div");
      row.className = "set-row";
      const label = document.createElement("label");
      label.textContent = name;
      const slider = document.createElement("input");
      slider.type = "range";
      slider.min = "20";
      slider.max = "100";
      slider.step = "5";
      slider.value = String(opacity[id]);
      slider.setAttribute("aria-label", `${name}: how solid`);
      const value = document.createElement("output");
      value.textContent = `${opacity[id]}%`;
      slider.addEventListener("input", () => {
        value.textContent = `${slider.value}%`;
        keepUi({ opacity: { ...ui().opacity, [id]: Number(slider.value) } });
        wearUi();
      });
      row.append(label, slider, value);
      el.append(row);
    }
    for (const [id, name] of HIDE) {
      const row = document.createElement("div");
      row.className = "set-row";
      const label = document.createElement("label");
      const box = document.createElement("input");
      box.type = "checkbox";
      box.checked = hide[id];
      box.addEventListener("change", () => {
        keepUi({ hide: { ...ui().hide, [id]: box.checked } });
        wearUi();
      });
      label.append(box, ` Hide ${name.charAt(0).toLowerCase()}${name.slice(1)}`);
      row.append(label);
      el.append(row);
    }
  }

  #drawPanels() {
    const el = $("set-panels");
    el.replaceChildren();
    const placed = panels(this.actions.groups());
    const labels = new Map(placed.map(({ id }) => [id, panelLabel(id)]));
    const keep = (next) => {
      keepUi({ panels: next });
      this.actions.arrange(next);
      this.#drawPanels();
    };
    placed.forEach((panel, at) => {
      const row = document.createElement("div");
      row.className = "set-row set-panel";
      const label = document.createElement("span");
      label.className = "set-panel-name";
      label.textContent = labels.get(panel.id);
      const sides = document.createElement("div");
      sides.className = "set-sides";
      sides.setAttribute("role", "group");
      sides.setAttribute("aria-label", `${labels.get(panel.id)}: which drawer`);
      for (const [side, name] of SIDES) {
        const choice = document.createElement("button");
        choice.type = "button";
        choice.textContent = name;
        choice.setAttribute("aria-pressed", String(side === panel.side));
        choice.addEventListener("click", () => {
          const next = placed.map((entry) => ({ ...entry }));
          next[at].side = side;
          keep(next);
        });
        sides.append(choice);
      }
      // Up and down among the panels of the same side.
      const beside = (by) => {
        let other = at + by;
        while (other >= 0 && other < placed.length && placed[other].side !== panel.side) other += by;
        return other >= 0 && other < placed.length ? other : null;
      };
      const move = (text, by) => {
        const button = document.createElement("button");
        button.type = "button";
        button.className = "ghost";
        button.textContent = text;
        const other = panel.side === "hidden" ? null : beside(by);
        button.disabled = other === null;
        button.setAttribute("aria-label", `${labels.get(panel.id)} ${by < 0 ? "up" : "down"}`);
        button.addEventListener("click", () => {
          const next = placed.map((entry) => ({ ...entry }));
          [next[at], next[other]] = [next[other], next[at]];
          keep(next);
        });
        return button;
      };
      row.append(label, sides, move("▲", -1), move("▼", 1));
      el.append(row);
    });
  }
}
