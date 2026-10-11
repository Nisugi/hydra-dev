// The phone's own touch wheel, and its editor. The wheel is the phone's
// (`store.js`, kind `wheel`), in the shape Hydra sends a character's wheel
// in, each slice with its command besides: `{ version, name, start, back,
// deadzone, aim_ms, nav_ms, slices: [{ label, color, command, slices }] }`.
// A slice with slices is a folder. What a slice sends goes to Hydra as the
// page keeps it (`button`), never read from a file of the computer's.
//
// The editor is a sheet, one level at a time: each slice's label, colour
// and command, or the folder it is, with its own level to open; ↑ ↓ ✕; a
// slice or a folder added; Save keeps the whole wheel.

import { read, write } from "./store.js";

/** The wheel's name, as a slice fired names it. */
export const NAME = "phone";

/** What a slice's colour may be. */
const COLORS = [null, "#d9b44f", "#d9534f", "#4f7fd9", "#6fbf73", "#b07fd9"];

/** `file` as the page keeps it: every field present and sound. */
export function normaliseWheel(file) {
  const number = (value, first) => (Number.isFinite(Number(value)) ? Number(value) : first);
  return {
    version: 1,
    name: NAME,
    own: true,
    start: number(file?.start, 0),
    back: typeof file?.back === "string" ? file.back : "down",
    deadzone: number(file?.deadzone, 0.5),
    aim_ms: number(file?.aim_ms, 150),
    nav_ms: number(file?.nav_ms, 150),
    slices: normaliseSlices(file?.slices, 0),
  };
}

function normaliseSlices(slices, depth) {
  if (!Array.isArray(slices) || depth > 6) return [];
  const sound = [];
  for (const raw of slices) {
    const label = String(raw?.label ?? "").trim();
    if (!label) continue;
    sound.push({
      label,
      color: /^#[0-9a-fA-F]{6}$/.test(raw.color ?? "") ? raw.color : null,
      span: Number.isFinite(Number(raw.span)) && raw.span !== null ? Number(raw.span) : null,
      inner: Number.isFinite(Number(raw.inner)) && raw.inner !== null ? Number(raw.inner) : null,
      back: false,
      none: false,
      command: String(raw.command ?? ""),
      slices: normaliseSlices(raw.slices, depth + 1),
    });
  }
  return sound;
}

/** The slices at `path` in `wheel`, each folder's place in turn. */
export function wheelLevel(wheel, path) {
  let level = wheel.slices;
  for (const at of path) level = level[at]?.slices ?? [];
  return level;
}

/**
 * The phone's wheel, kept and edited. `actions`: `form(title, el)` opens a
 * sheet holding `el`; `close()` closes it; `changed()` is told when the
 * wheel changed.
 */
export class WheelEditor {
  constructor(actions) {
    this.actions = actions;
    this.wheel = normaliseWheel(read("wheel"));
  }

  /** `file`, a wheel from elsewhere, made the phone's and kept. */
  replace(file) {
    this.wheel = normaliseWheel(file);
    write("wheel", this.wheel);
    this.actions.changed();
  }

  /** The wheel, to show; `null` with no slice. */
  shown() {
    return this.wheel.slices.length ? this.wheel : null;
  }

  /** The command of the slice at `path`; `null` for a folder or nothing. */
  command(path) {
    const level = wheelLevel(this.wheel, path.slice(0, -1));
    const slice = level[path[path.length - 1]];
    if (!slice || slice.slices.length) return null;
    return slice.command;
  }

  /** Open the editor at the top; `path` opens a folder's level. */
  open(path = [], working = null) {
    const wheel = working ?? structuredClone(this.wheel);
    const level = wheelLevel(wheel, path);
    const form = document.createElement("form");
    form.className = "pbtn-form wheel-form";
    form.addEventListener("submit", (event) => event.preventDefault());

    const crumbs = document.createElement("div");
    crumbs.className = "wheel-crumbs";
    if (path.length) {
      const back = document.createElement("button");
      back.type = "button";
      back.className = "ghost";
      back.textContent = "◀ Back";
      back.addEventListener("click", () => this.open(path.slice(0, -1), wheel));
      crumbs.append(back);
    }
    const here = document.createElement("span");
    let named = [];
    let walk = wheel.slices;
    for (const at of path) {
      named.push(walk[at]?.label ?? "?");
      walk = walk[at]?.slices ?? [];
    }
    here.textContent = path.length ? named.join(" › ") : "The wheel";
    crumbs.append(here);
    form.append(crumbs);

    const rows = document.createElement("div");
    rows.className = "wheel-rows";
    const draw = () => {
      rows.replaceChildren();
      if (!level.length) {
        const said = document.createElement("p");
        said.className = "muted small";
        said.textContent = "No slice yet.";
        rows.append(said);
      }
      level.forEach((slice, at) => {
        const row = document.createElement("div");
        row.className = "wheel-row";
        const label = document.createElement("input");
        label.type = "text";
        label.value = slice.label;
        label.placeholder = "Label";
        label.autocomplete = "off";
        label.addEventListener("input", () => (slice.label = label.value));
        const color = document.createElement("select");
        color.setAttribute("aria-label", "Colour");
        for (const value of COLORS) {
          const option = document.createElement("option");
          option.value = value ?? "";
          option.textContent = value ?? "No colour";
          if (value) option.style.background = value;
          color.append(option);
        }
        color.value = slice.color ?? "";
        color.addEventListener("change", () => (slice.color = color.value || null));
        let what;
        if (slice.slices.length) {
          what = document.createElement("button");
          what.type = "button";
          what.className = "entry";
          what.textContent = `Folder: ${slice.slices.length} inside ▸`;
          what.addEventListener("click", () => this.open([...path, at], wheel));
        } else {
          what = document.createElement("input");
          what.type = "text";
          what.value = slice.command;
          what.placeholder = "Command; \\\\r between lines";
          what.autocomplete = "off";
          what.autocapitalize = "off";
          what.spellcheck = false;
          what.addEventListener("input", () => (slice.command = what.value));
        }
        const move = (text, by) => {
          const button = document.createElement("button");
          button.type = "button";
          button.className = "ghost";
          button.textContent = text;
          const to = at + by;
          button.disabled = to < 0 || to >= level.length;
          button.setAttribute("aria-label", `${slice.label} ${by < 0 ? "earlier" : "later"}`);
          button.addEventListener("click", () => {
            [level[at], level[to]] = [level[to], level[at]];
            draw();
          });
          return button;
        };
        const gone = document.createElement("button");
        gone.type = "button";
        gone.className = "ghost";
        gone.textContent = "✕";
        gone.setAttribute("aria-label", `Take ${slice.label} away`);
        gone.addEventListener("click", () => {
          level.splice(at, 1);
          draw();
        });
        row.append(label, color, what, move("▲", -1), move("▼", 1), gone);
        rows.append(row);
      });
    };
    draw();
    form.append(rows);

    const adds = document.createElement("div");
    adds.className = "pbtn-actions";
    const add = (text, make) => {
      const button = document.createElement("button");
      button.type = "button";
      button.textContent = text;
      button.addEventListener("click", () => {
        level.push(make());
        draw();
      });
      adds.append(button);
    };
    const blank = () => ({ label: "", color: null, span: null, inner: null, back: false, none: false, command: "", slices: [] });
    add("＋ A slice", blank);
    add("＋ A folder", () => ({ ...blank(), label: "Folder", slices: [blank()] }));
    form.append(adds);

    const said = document.createElement("p");
    said.className = "pbtn-said";
    said.hidden = true;
    form.append(said);
    const actions = document.createElement("div");
    actions.className = "pbtn-actions";
    const save = document.createElement("button");
    save.type = "submit";
    save.textContent = "Save the wheel";
    save.addEventListener("click", () => {
      const kept = normaliseWheel(wheel);
      this.wheel = kept;
      write("wheel", kept);
      this.actions.changed();
      this.actions.close();
    });
    actions.append(save);
    form.append(actions);
    this.actions.form("The phone's wheel", form);
  }
}
