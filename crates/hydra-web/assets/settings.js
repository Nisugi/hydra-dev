// The page's own settings, kept on this device: its shape, its text size,
// the theme it wears, and which sections the status drawer shows, in what
// order. Each is kept in this browser and applied at once.

const KEYS = {
  shape: "hydra.shape",
  text: "hydra.text",
  theme: "hydra.theme",
  drawer: "hydra.drawer",
};

/** The status drawer's sections, in their first order. */
export const SECTIONS = [
  ["room", "Room"],
  ["hands", "Hands"],
  ["conditions", "Conditions"],
  ["spells", "Active spells"],
  ["cooldowns", "Cooldowns"],
  ["injuries", "Injuries"],
  ["known-spells", "Known spells"],
];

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

/** The text size, in percent of the page's own. */
export function textSize() {
  const size = Number(stored(KEYS.text));
  return Number.isFinite(size) && size >= 75 && size <= 200 ? size : 100;
}

/** The text size worn: the workspace's scale and the story's size. */
export function wearTextSize(size = textSize()) {
  const root = document.documentElement.style;
  root.setProperty("--font-scale", `${size}%`);
  root.setProperty("--story-size", `${(15 * size) / 100}px`);
}

/** The theme this device wears; none, the window's. */
export function chosenTheme() {
  return stored(KEYS.theme);
}

/** The drawer's sections, in order, each shown or not. */
export function drawerSections() {
  let kept = [];
  try {
    kept = JSON.parse(stored(KEYS.drawer) || "[]");
  } catch {
    kept = [];
  }
  const known = new Map(SECTIONS);
  const sections = (Array.isArray(kept) ? kept : [])
    .filter((entry) => known.has(entry?.id))
    .map((entry) => ({ id: entry.id, shown: entry.shown !== false }));
  for (const [id] of SECTIONS) {
    if (!sections.some((entry) => entry.id === id)) sections.push({ id, shown: true });
  }
  return sections;
}

/**
 * The settings panel. `shapes`, the shapes to choose from, `[id, label]`;
 * `actions`: `shape()` the shape chosen now, `roomy()` whether the screen
 * fits every shape, `reshape()` after the shape changed, `wear(name)` the
 * theme chosen, `arrange(sections)` the drawer's sections changed.
 */
export class Settings {
  constructor(shapes, actions) {
    this.shapes = shapes;
    this.actions = actions;
    this.themes = [];
    $("settings-close").addEventListener("click", () => this.close());
    $("set-text").addEventListener("input", () => {
      const size = Number($("set-text").value);
      store(KEYS.text, size === 100 ? null : String(size));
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
    this.#drawDrawer();
    $("settings").hidden = false;
  }

  close() {
    $("settings").hidden = true;
  }

  #drawShape() {
    const chosen = stored(KEYS.shape) || "auto";
    const roomy = this.actions.roomy();
    const el = $("set-shape");
    el.replaceChildren();
    for (const [id, label] of this.shapes) {
      const choice = document.createElement("button");
      choice.type = "button";
      choice.className = "entry";
      choice.setAttribute("aria-pressed", String(id === chosen));
      const narrow = !roomy && (id === "medium" || id === "workspace");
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

  #drawDrawer() {
    const el = $("set-drawer");
    el.replaceChildren();
    const sections = drawerSections();
    const labels = new Map(SECTIONS);
    const keep = (next) => {
      store(KEYS.drawer, JSON.stringify(next));
      this.actions.arrange(next);
      this.#drawDrawer();
    };
    sections.forEach((section, at) => {
      const row = document.createElement("div");
      row.className = "set-row";
      const label = document.createElement("label");
      const box = document.createElement("input");
      box.type = "checkbox";
      box.checked = section.shown;
      box.addEventListener("change", () => {
        const next = sections.map((entry) => ({ ...entry }));
        next[at].shown = box.checked;
        keep(next);
      });
      label.append(box, ` ${labels.get(section.id)}`);
      const move = (text, by, disabled) => {
        const button = document.createElement("button");
        button.type = "button";
        button.className = "ghost";
        button.textContent = text;
        button.disabled = disabled;
        button.setAttribute("aria-label", `${labels.get(section.id)} ${by < 0 ? "up" : "down"}`);
        button.addEventListener("click", () => {
          const next = sections.map((entry) => ({ ...entry }));
          const [moved] = next.splice(at, 1);
          next.splice(at + by, 0, moved);
          keep(next);
        });
        return button;
      };
      row.append(label, move("▲", -1, at === 0), move("▼", 1, at === sections.length - 1));
      el.append(row);
    });
  }
}
