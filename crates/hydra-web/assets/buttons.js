// The phone's own buttons: each a label and a command, in a named group,
// pressed from a group's panel in a drawer, from the rail above the input,
// or floating over the story. What a tap does is the button's: send the
// command, type it into the input, type it and send, or do something on the
// page; one with options opens a sheet to pick from; one that asks first
// confirms. The command goes to Hydra as the page keeps it (`button`), and
// Hydra sends each of its lines as typed, never a hotbar press.
//
// A long press on a button opens a sheet to edit it, or move it among its
// group; the ＋ at a panel's foot and on the rail adds one. A floating
// button is held to be moved instead, anywhere over the story; where it is
// left is kept with it. The editor is a
// sheet: label, command, what a tap does, options, asking first, colour,
// opacity, shape, size, and where it shows.
//
// The file is the phone's (`store.js`, kind `buttons`): `{ version, groups:
// [{ name, buttons: [{ id, label, command, tap, action, options, confirm,
// color, opacity, shape, size, float }] }] }`.

import { read, write } from "./store.js";

/** What a tap does. */
export const TAPS = [
  ["send", "Send the command"],
  ["type", "Type it into the input"],
  ["type_send", "Type it, then send"],
  ["app", "Do something on the page"],
];

/** What a page action can be. */
export const ACTIONS = [
  ["drawer_left", "Open the left drawer"],
  ["drawer_right", "Open the right drawer"],
  ["inventory", "Open the inventory"],
  ["tasks", "Open the tasks"],
  ["trainer", "Open the skill trainer"],
  ["settings", "Open the settings"],
  ["wheel_editor", "Edit the wheel"],
  ["hub", "Back to the hub"],
];

/** A button's shapes. */
export const SHAPES = ["circle", "square", "rect"];

/** How big a button can be, in pixels. */
export const SIZE = { least: 36, most: 96, first: 48 };

/** The colours offered first; any other is typed. */
const COLORS = ["#d9b44f", "#d9534f", "#4f7fd9", "#6fbf73", "#b07fd9"];

/** How long a press holds before it is a long press. */
const HOLD_MS = 450;
/** How far a held finger may move and still be holding. */
const HOLD_SLIP = 8;

/** Where a floating button starts. */
const FIRST_FLOAT = { x: 0.8, y: 0.2 };

/** The id of a group's panel. */
export function groupPanel(name) {
  return `group:${name}`;
}

/** A new id, unlike any in `taken`. */
function newId(taken) {
  let id;
  do {
    id = Math.random().toString(36).slice(2, 7);
  } while (taken.has(id));
  return id;
}

/** `file` as the page keeps it: every field present and sound. */
export function normalise(file) {
  const taken = new Set();
  const groups = [];
  for (const group of Array.isArray(file?.groups) ? file.groups : []) {
    const name = String(group?.name ?? "").trim();
    if (!name || groups.some((other) => other.name === name)) continue;
    const buttons = [];
    for (const raw of Array.isArray(group.buttons) ? group.buttons : []) {
      const button = normaliseButton(raw, taken);
      if (button) buttons.push(button);
    }
    groups.push({ name, buttons });
  }
  return { version: 1, groups };
}

function normaliseButton(raw, taken) {
  if (!raw || typeof raw !== "object") return null;
  const label = String(raw.label ?? "").trim();
  if (!label) return null;
  let id = typeof raw.id === "string" && raw.id && !taken.has(raw.id) ? raw.id : newId(taken);
  taken.add(id);
  const tap = TAPS.some(([key]) => key === raw.tap) ? raw.tap : "send";
  const action = ACTIONS.some(([key]) => key === raw.action) ? raw.action : null;
  const options = (Array.isArray(raw.options) ? raw.options : [])
    .map((option) => ({
      label: String(option?.label ?? "").trim(),
      command: String(option?.command ?? ""),
      tap: option?.tap === "type" || option?.tap === "type_send" ? option.tap : "send",
      confirm: option?.confirm === true,
    }))
    .filter((option) => option.label);
  const size = Number(raw.size);
  const opacity = Number(raw.opacity);
  const float = raw.float && Number.isFinite(raw.float.x) && Number.isFinite(raw.float.y)
    ? { x: Math.min(0.95, Math.max(0.05, raw.float.x)), y: Math.min(0.95, Math.max(0.05, raw.float.y)) }
    : null;
  return {
    id,
    label,
    command: String(raw.command ?? ""),
    tap,
    action,
    options,
    confirm: raw.confirm === true,
    color: /^#[0-9a-fA-F]{6}$/.test(raw.color ?? "") ? raw.color : null,
    opacity: Number.isFinite(opacity) ? Math.min(100, Math.max(20, Math.round(opacity))) : 100,
    shape: SHAPES.includes(raw.shape) ? raw.shape : "rect",
    size: Number.isFinite(size) ? Math.min(SIZE.most, Math.max(SIZE.least, Math.round(size))) : SIZE.first,
    float,
  };
}

/**
 * The phone's buttons, loaded, drawn and pressed. `actions`: `send(command)`
 * sends it through Hydra; `type(text)` puts it in the input; `line()` is
 * what the input holds, and `clear()` empties it; `app(action)` does the
 * page action; `sheet(title, entries)` opens a sheet of `{ label, run }`;
 * `changed()` is told when the file changed, to draw again; `form(title,
 * el)` opens a sheet holding `el`, and `close()` closes the sheet.
 */
export class Buttons {
  constructor(actions) {
    this.actions = actions;
    this.file = normalise(read("buttons"));
  }

  /** The groups' names, in the file's order. */
  groups() {
    return this.file.groups.map((group) => group.name);
  }

  /** The group called `name`, if there is one. */
  group(name) {
    return this.file.groups.find((group) => group.name === name) ?? null;
  }

  /** Every button floating over the story. */
  floating() {
    return this.file.groups.flatMap((group) => group.buttons.filter((button) => button.float));
  }

  /** The button `id`, and its group, if there is one. */
  find(id) {
    for (const group of this.file.groups) {
      const button = group.buttons.find((each) => each.id === id);
      if (button) return { group, button };
    }
    return null;
  }

  /** Keep `file` as the phone's buttons, and draw again. */
  keep(file) {
    this.file = normalise(file);
    write("buttons", this.file);
    this.actions.changed();
  }

  /** Press `button`: what its tap says, after its options or its asking. */
  press(button) {
    if (button.options.length) {
      this.actions.sheet(
        button.label,
        button.options.map((option) => ({
          label: option.label,
          run: () => this.#after(option.confirm, option.label, () => this.#do(option.tap, option.command, null)),
        })),
      );
      return;
    }
    this.#after(button.confirm, button.label, () => this.#do(button.tap, button.command, button.action));
  }

  #after(confirm, label, then) {
    if (!confirm) {
      then();
      return;
    }
    this.actions.sheet(`${label}?`, [{ label: `Yes, ${label}`, run: then }]);
  }

  #do(tap, command, action) {
    const { send, type, line, clear, app } = this.actions;
    switch (tap) {
      case "type":
        type(command);
        break;
      case "type_send": {
        type(command);
        const typed = line();
        if (typed.trim()) {
          send(typed);
          clear();
        }
        break;
      }
      case "app":
        if (action) app(action);
        break;
      default:
        if (command.trim()) send(command);
    }
  }

  /**
   * `button`'s face: tapped, it is pressed; held, its sheet opens to edit
   * or move it, unless `onHold` says otherwise.
   */
  face(button, onHold = null) {
    const el = document.createElement("button");
    el.type = "button";
    el.className = `pbtn ${button.shape}`;
    el.dataset.button = button.id;
    el.textContent = button.label;
    el.title = button.command || button.label;
    el.style.setProperty("--pbtn-size", `${button.size}px`);
    el.style.opacity = String(button.opacity / 100);
    if (button.color) el.style.setProperty("--pbtn-color", button.color);
    let held = false;
    el.addEventListener("click", () => {
      if (held) held = false;
      else this.press(button);
    });
    this.hold(el, (event) => {
      held = true;
      if (onHold) onHold(event);
      else this.arrange(button.id);
    });
    return el;
  }

  /**
   * The floating buttons over the story, into `layer`, each where its
   * `float` says within `wrap`'s box; held, one is dragged, and where it is
   * let go is kept.
   */
  renderFloating(layer, wrap) {
    layer.replaceChildren();
    for (const button of this.floating()) {
      let dragging = false;
      const el = this.face(button, (event) => {
        dragging = true;
        el.classList.add("lifted");
        el.setPointerCapture?.(event.pointerId);
      });
      el.classList.add("floating");
      el.style.left = `${button.float.x * 100}%`;
      el.style.top = `${button.float.y * 100}%`;
      el.addEventListener("pointermove", (event) => {
        if (!dragging) return;
        event.preventDefault();
        const area = wrap.getBoundingClientRect();
        const half = { x: el.offsetWidth / 2, y: el.offsetHeight / 2 };
        const x = Math.min(Math.max(event.clientX, area.left + half.x), area.right - half.x);
        const y = Math.min(Math.max(event.clientY, area.top + half.y), area.bottom - half.y);
        el.style.left = `${((x - area.left - half.x) / area.width) * 100}%`;
        el.style.top = `${((y - area.top - half.y) / area.height) * 100}%`;
      });
      const drop = () => {
        if (!dragging) return;
        dragging = false;
        el.classList.remove("lifted");
        const area = wrap.getBoundingClientRect();
        const box = el.getBoundingClientRect();
        const file = structuredClone(this.file);
        const kept = file.groups.flatMap((group) => group.buttons).find((each) => each.id === button.id);
        if (kept) {
          kept.float = {
            x: (box.left - area.left) / area.width,
            y: (box.top - area.top) / area.height,
          };
          this.keep(file);
        }
      };
      el.addEventListener("pointerup", drop);
      el.addEventListener("pointercancel", drop);
      layer.append(el);
    }
  }

  /** `then()` once `el` has been held [`HOLD_MS`] without slipping. */
  hold(el, then) {
    let timer = null;
    let from = null;
    const stop = () => {
      clearTimeout(timer);
      timer = null;
    };
    el.addEventListener("pointerdown", (event) => {
      from = { x: event.clientX, y: event.clientY };
      stop();
      timer = setTimeout(() => {
        timer = null;
        then(event);
      }, HOLD_MS);
    });
    el.addEventListener("pointermove", (event) => {
      if (timer && from && Math.hypot(event.clientX - from.x, event.clientY - from.y) > HOLD_SLIP) stop();
    });
    for (const end of ["pointerup", "pointercancel", "pointerleave"]) el.addEventListener(end, stop);
    el.addEventListener("contextmenu", (event) => event.preventDefault());
  }

  /** The sheet for the button `id`: edit it, or move it among its group. */
  arrange(id) {
    const found = this.find(id);
    if (!found) return;
    const { group, button } = found;
    const at = group.buttons.indexOf(button);
    const move = (to) => () => {
      const file = structuredClone(this.file);
      const buttons = file.groups.find((each) => each.name === group.name).buttons;
      const [moved] = buttons.splice(at, 1);
      buttons.splice(to, 0, moved);
      this.keep(file);
    };
    this.actions.sheet(button.label, [
      { label: "Edit…", run: () => this.edit(id) },
      { label: "Move earlier", run: move(at - 1), disabled: at === 0 },
      { label: "Move later", run: move(at + 1), disabled: at === group.buttons.length - 1 },
      { label: "Move to the front", run: move(0), disabled: at === 0 },
    ]);
  }

  /** A ＋ that opens the editor for a new button in the group `name`. */
  adder(name) {
    const el = document.createElement("button");
    el.type = "button";
    el.className = "pbtn-add";
    el.textContent = "＋";
    el.title = "A new button";
    el.setAttribute("aria-label", `A new button in ${name}`);
    el.addEventListener("click", () => this.edit(null, name));
    return el;
  }

  /**
   * The editor, as a sheet: for the button `id`, or a new one in the group
   * `inGroup` when `id` is null.
   */
  edit(id, inGroup = null) {
    const found = id ? this.find(id) : null;
    const button = found?.button ?? normaliseButton({ label: "New" }, new Set());
    if (!found) button.label = "";
    const groupName = found?.group.name ?? inGroup ?? this.groups()[0] ?? "";
    const form = document.createElement("form");
    form.className = "pbtn-form";
    form.addEventListener("submit", (event) => event.preventDefault());
    const field = (label, control) => {
      const row = document.createElement("label");
      row.className = "pbtn-field";
      const name = document.createElement("span");
      name.textContent = label;
      row.append(name, control);
      form.append(row);
      return control;
    };
    const text = (value, hint = "") => {
      const input = document.createElement("input");
      input.type = "text";
      input.value = value;
      input.placeholder = hint;
      input.autocomplete = "off";
      input.autocapitalize = "off";
      input.spellcheck = false;
      return input;
    };
    const select = (choices, value) => {
      const el = document.createElement("select");
      for (const [key, name] of choices) {
        const option = document.createElement("option");
        option.value = key;
        option.textContent = name;
        el.append(option);
      }
      el.value = value;
      return el;
    };
    const label = field("Label", text(button.label, "What it says"));
    const command = field("Command", text(button.command, "What it sends; \\r between lines"));
    const tap = field("On tap", select(TAPS, button.tap));
    const action = field("Page action", select(ACTIONS, button.action ?? ACTIONS[0][0]));
    const actionRow = action.parentElement;
    const showAction = () => {
      actionRow.hidden = tap.value !== "app";
      command.parentElement.hidden = tap.value === "app";
    };
    tap.addEventListener("change", showAction);
    showAction();

    // Options: each a label, a command, its tap, and whether it asks.
    const options = structuredClone(button.options);
    const optionsEl = document.createElement("div");
    optionsEl.className = "pbtn-options";
    const drawOptions = () => {
      optionsEl.replaceChildren();
      const head = document.createElement("div");
      head.className = "pbtn-options-head";
      head.textContent = options.length ? "Options: a tap picks one" : "No options: a tap does the command";
      optionsEl.append(head);
      options.forEach((option, at) => {
        const row = document.createElement("div");
        row.className = "pbtn-option";
        const optLabel = text(option.label, "Label");
        optLabel.addEventListener("input", () => (option.label = optLabel.value));
        const optCommand = text(option.command, "Command");
        optCommand.addEventListener("input", () => (option.command = optCommand.value));
        const optTap = select(TAPS.filter(([key]) => key !== "app"), option.tap);
        optTap.addEventListener("change", () => (option.tap = optTap.value));
        const ask = document.createElement("label");
        const askBox = document.createElement("input");
        askBox.type = "checkbox";
        askBox.checked = option.confirm;
        askBox.addEventListener("change", () => (option.confirm = askBox.checked));
        ask.append(askBox, " Ask");
        const gone = document.createElement("button");
        gone.type = "button";
        gone.className = "ghost";
        gone.textContent = "✕";
        gone.setAttribute("aria-label", "Take this option away");
        gone.addEventListener("click", () => {
          options.splice(at, 1);
          drawOptions();
        });
        row.append(optLabel, optCommand, optTap, ask, gone);
        optionsEl.append(row);
      });
      const add = document.createElement("button");
      add.type = "button";
      add.className = "entry";
      add.textContent = "＋ Add an option";
      add.addEventListener("click", () => {
        options.push({ label: "", command: "", tap: "send", confirm: false });
        drawOptions();
      });
      optionsEl.append(add);
    };
    drawOptions();
    form.append(optionsEl);

    const confirmRow = document.createElement("label");
    confirmRow.className = "pbtn-check";
    const confirm = document.createElement("input");
    confirm.type = "checkbox";
    confirm.checked = button.confirm;
    confirmRow.append(confirm, " Ask before doing it");
    form.append(confirmRow);

    // Colour: the swatches, none, or one typed.
    const colorRow = document.createElement("div");
    colorRow.className = "pbtn-colors";
    let color = button.color;
    const picker = document.createElement("input");
    picker.type = "color";
    picker.value = color ?? "#888888";
    picker.setAttribute("aria-label", "Another colour");
    const drawColors = () => {
      colorRow.replaceChildren();
      const swatch = (value, name) => {
        const el = document.createElement("button");
        el.type = "button";
        el.className = "pbtn-swatch";
        el.title = name;
        el.setAttribute("aria-label", name);
        el.setAttribute("aria-pressed", String(value === color));
        if (value) el.style.background = value;
        else el.textContent = "∅";
        el.addEventListener("click", () => {
          color = value;
          drawColors();
        });
        return el;
      };
      colorRow.append(swatch(null, "No colour"));
      for (const value of COLORS) colorRow.append(swatch(value, value));
      colorRow.append(picker);
    };
    picker.addEventListener("input", () => {
      color = picker.value;
      drawColors();
    });
    drawColors();
    field("Colour", colorRow);

    const opacity = document.createElement("input");
    opacity.type = "range";
    opacity.min = "20";
    opacity.max = "100";
    opacity.step = "5";
    opacity.value = String(button.opacity);
    field("Opacity", opacity);
    const shape = field(
      "Shape",
      select(
        [
          ["circle", "Circle"],
          ["square", "Square"],
          ["rect", "Rectangle"],
        ],
        button.shape,
      ),
    );
    const size = document.createElement("input");
    size.type = "range";
    size.min = String(SIZE.least);
    size.max = String(SIZE.most);
    size.step = "4";
    size.value = String(button.size);
    field("Size", size);

    // Where: a group, a new one, or floating; kept in its group either way.
    const places = this.groups().map((name) => [name, `In ${name}`]);
    places.push(["+new", "A new group…"]);
    const place = field("Show in", select(places, groupName || "+new"));
    const newGroup = field("New group's name", text("", "Name"));
    const showNew = () => (newGroup.parentElement.hidden = place.value !== "+new");
    place.addEventListener("change", showNew);
    showNew();
    const floatRow = document.createElement("label");
    floatRow.className = "pbtn-check";
    const floating = document.createElement("input");
    floating.type = "checkbox";
    floating.checked = Boolean(button.float);
    floatRow.append(floating, " Floating over the story too");
    form.append(floatRow);

    const said = document.createElement("p");
    said.className = "pbtn-said";
    said.hidden = true;
    form.append(said);
    const row = document.createElement("div");
    row.className = "pbtn-actions";
    const save = document.createElement("button");
    save.type = "submit";
    save.textContent = "Save";
    save.addEventListener("click", () => {
      const next = {
        ...button,
        label: label.value.trim(),
        command: command.value,
        tap: tap.value,
        action: tap.value === "app" ? action.value : null,
        options: options.filter((option) => option.label.trim()),
        confirm: confirm.checked,
        color,
        opacity: Number(opacity.value),
        shape: shape.value,
        size: Number(size.value),
        float: floating.checked ? (button.float ?? FIRST_FLOAT) : null,
      };
      const into = place.value === "+new" ? newGroup.value.trim() : place.value;
      if (!next.label) {
        said.textContent = "A button needs a label.";
        said.hidden = false;
        return;
      }
      if (!into) {
        said.textContent = "A new group needs a name.";
        said.hidden = false;
        return;
      }
      this.put(next, into);
      this.actions.close();
    });
    row.append(save);
    if (found) {
      const remove = document.createElement("button");
      remove.type = "button";
      remove.className = "pbtn-remove";
      remove.textContent = "Delete";
      remove.addEventListener("click", () => {
        this.actions.sheet(`Delete ${button.label}?`, [
          { label: "Yes, delete it", run: () => this.remove(id) },
        ]);
      });
      row.append(remove);
    }
    form.append(row);
    this.actions.form(found ? button.label : "A new button", form);
    label.focus();
  }

  /** Keep `button` in the group `into`, moved there if it was elsewhere. */
  put(button, into) {
    const file = structuredClone(this.file);
    for (const group of file.groups) {
      group.buttons = group.buttons.filter((each) => each.id !== button.id);
    }
    let group = file.groups.find((each) => each.name === into);
    if (!group) {
      group = { name: into, buttons: [] };
      file.groups.push(group);
    }
    group.buttons.push(button);
    // A group left empty by a move is gone with it.
    file.groups = file.groups.filter((each) => each.buttons.length || each === group);
    this.keep(file);
  }

  /** The button `id` taken away; its group too, once empty. */
  remove(id) {
    const file = structuredClone(this.file);
    for (const group of file.groups) {
      group.buttons = group.buttons.filter((each) => each.id !== id);
    }
    file.groups = file.groups.filter((group) => group.buttons.length);
    this.keep(file);
  }

  /** The group `name`'s buttons into `el`, as a panel shows them. */
  renderGroup(el, name) {
    el.replaceChildren();
    const group = this.group(name);
    if (!group) return;
    for (const button of group.buttons) el.append(this.face(button));
    el.append(this.adder(name));
  }

  /**
   * The rail into `el`: the group `name`'s buttons in a row, and the
   * group's name first, which `choose()` answers with a sheet of groups.
   */
  renderRail(el, name, choose) {
    el.replaceChildren();
    const group = this.group(name) ?? this.file.groups[0] ?? null;
    const head = document.createElement("button");
    head.type = "button";
    head.className = "rail-group";
    head.textContent = group?.name ?? "No group";
    head.title = "Which group the rail shows";
    head.addEventListener("click", choose);
    el.append(head);
    const row = document.createElement("div");
    row.className = "rail-buttons";
    for (const button of group?.buttons ?? []) row.append(this.face(button));
    row.append(this.adder(group?.name ?? ""));
    el.append(row);
  }
}
