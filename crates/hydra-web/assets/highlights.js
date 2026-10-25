// The highlights editor: every highlight, by category, each switched on or
// off where it is listed; the one chosen, or a new one, in a form. Hydra
// makes each change as the window's editor does, to every character at
// once and to its highlights file. What the form does not show of a
// highlight (a send, a condition, a timer) Hydra keeps as it was.

import { WhenEditor } from "./when.js";

const $ = (id) => document.getElementById(id);

/** What a new highlight's form starts as. */
const NEW = {
  category: "",
  find: "",
  pattern: false,
  case_sensitive: false,
  whole_word: false,
  color: "",
  background: "",
  line: false,
  squelch: false,
  substitute: "",
  sound: "",
  alert: null,
  notify: null,
  push: null,
  off: false,
};

/** `#rrggbb` as a colour input takes it, or none. */
function hex(color) {
  return /^#[0-9a-f]{6}$/i.test(color || "") ? color.toLowerCase() : null;
}

/** The most of a selection a highlight is offered for. */
const OFFER_MOST = 200;

/**
 * While words in a story or a stream are selected, `button` offers a new
 * highlight of them, opened in `editor`: a long press selects words on a
 * phone, so the platform's own selection is used rather than fought.
 */
export function offerSelection(button, editor) {
  let words = "";
  document.addEventListener("selectionchange", () => {
    const selection = document.getSelection();
    const text = (selection?.toString() ?? "").split("\n")[0].trim();
    const node = selection?.anchorNode;
    const el = node?.nodeType === Node.TEXT_NODE ? node.parentElement : node;
    const inStory = Boolean(el?.closest?.(".story, .text-output"));
    words = inStory && text.length <= OFFER_MOST ? text : "";
    button.hidden = !words;
  });
  // Pressing the button keeps the selection, so the words are still there.
  button.addEventListener("pointerdown", (event) => event.preventDefault());
  button.addEventListener("click", () => {
    if (!words) return;
    const chosen = words;
    document.getSelection()?.removeAllRanges();
    button.hidden = true;
    editor.startFrom(chosen);
  });
}

/**
 * The editor. `send(message)` sends Hydra a message; it answers with
 * `highlights` (to [`set`]) and `highlighted` (to [`done`]).
 */
export class HighlightEditor {
  constructor(send) {
    this.send = send;
    this.categories = [];
    this.rules = [];
    this.sounds = [];
    this.expanded = new Set();
    // The highlight in the form: its name, `null` for a new one; none
    // while the list shows.
    this.chosen = undefined;
    $("hl-close").addEventListener("click", () => this.close());
    this.when = new WhenEditor($("hl-when"));
    $("hl-speak-on").addEventListener("change", () => {
      $("hl-speak").disabled = !$("hl-speak-on").checked;
    });
    $("hl-back").addEventListener("click", () => this.#showList());
    $("hl-new").addEventListener("click", () => this.#showForm(null));
    $("hl-filter").addEventListener("input", () => this.#drawList());
    $("hl-form").addEventListener("submit", (event) => {
      event.preventDefault();
      this.#save();
    });
    $("hl-remove").addEventListener("click", () => {
      if (typeof this.chosen !== "string") return;
      if (confirm(`Take the trigger ${this.chosen} away?`)) {
        this.send({ t: "highlight_remove", name: this.chosen });
      }
    });
    for (const [box, input] of [
      ["hl-color-on", "hl-color"],
      ["hl-ground-on", "hl-ground"],
    ]) {
      $(input).addEventListener("input", () => {
        delete $(input).dataset.kept;
        $(box).checked = true;
        this.#sample();
      });
      $(box).addEventListener("change", () => this.#sample());
    }
    for (const [box, input] of [
      ["hl-alert-on", "hl-alert"],
      ["hl-notify-on", "hl-notify"],
      ["hl-push-on", "hl-push"],
    ]) {
      $(box).addEventListener("change", () => {
        $(input).disabled = !$(box).checked;
      });
    }
    for (const id of ["hl-find", "hl-pattern", "hl-line"]) {
      $(id).addEventListener("input", () => this.#sample());
    }
  }

  get isOpen() {
    return !$("highlights").hidden;
  }

  open() {
    $("highlights").hidden = false;
    this.#showList();
    this.send({ t: "highlights", open: true });
  }

  close() {
    $("highlights").hidden = true;
    this.send({ t: "highlights", open: false });
  }

  /** A new highlight of `words`, in the form. */
  startFrom(words) {
    $("highlights").hidden = false;
    this.send({ t: "highlights", open: true });
    this.#showForm(null);
    $("hl-find").value = words;
    $("hl-name").value = words.length > 40 ? `${words.slice(0, 40)}…` : words;
    this.#sample();
  }

  /** The page joined Hydra again: an open editor asks for them again. */
  reopened() {
    if (this.isOpen) this.send({ t: "highlights", open: true });
  }

  /** Every highlight, as Hydra has them now. */
  set(message) {
    this.categories = message.categories;
    this.rules = message.rules;
    this.sounds = message.sounds;
    if (this.chosen === undefined) this.#drawList();
    else this.#drawChoices();
  }

  /** What a change asked did: the list again once a form's change is made. */
  done(message) {
    this.#say(message.text);
    if (message.done && this.chosen !== undefined) this.#showList();
  }

  #say(text) {
    $("hl-said").textContent = text || "";
    $("hl-said").hidden = !text;
  }

  #showList() {
    this.chosen = undefined;
    $("hl-form").hidden = true;
    $("hl-back").hidden = true;
    $("hl-list").hidden = false;
    $("hl-title").textContent = "Triggers";
    this.#drawList();
  }

  #drawList() {
    const filter = $("hl-filter").value.trim().toLowerCase();
    const shows = (rule) =>
      !filter ||
      [rule.name, rule.form.category, rule.form.find].some((said) =>
        (said || "").toLowerCase().includes(filter),
      );
    $("hl-count").textContent = `${this.rules.length} trigger(s)`;
    const groups = $("hl-groups");
    groups.replaceChildren();
    for (const category of this.categories) {
      const rules = this.rules.filter(
        (rule) => (rule.form.category || "General") === category.name && shows(rule),
      );
      if (filter && rules.length === 0) continue;
      const open = filter !== "" || this.expanded.has(category.name);
      const head = document.createElement("div");
      head.className = "hl-category";
      const on = document.createElement("input");
      on.type = "checkbox";
      on.checked = category.on;
      on.setAttribute("aria-label", `${category.name} on`);
      on.addEventListener("change", () =>
        this.send({ t: "highlight_switch", name: category.name, on: on.checked }),
      );
      const name = document.createElement("button");
      name.type = "button";
      name.className = "hl-category-name";
      name.setAttribute("aria-expanded", String(open));
      name.textContent = `${open ? "▾" : "▸"} ${category.name} (${rules.length})`;
      name.addEventListener("click", () => {
        if (this.expanded.has(category.name)) this.expanded.delete(category.name);
        else this.expanded.add(category.name);
        this.#drawList();
      });
      head.append(on, name);
      groups.append(head);
      if (!open) continue;
      const list = document.createElement("div");
      list.className = "hl-rules";
      if (!category.on) list.classList.add("off");
      for (const rule of rules) list.append(this.#row(rule));
      groups.append(list);
    }
  }

  /** One highlight in the list: its switch, a swatch, and its name. */
  #row(rule) {
    const row = document.createElement("div");
    row.className = "hl-row";
    const on = document.createElement("input");
    on.type = "checkbox";
    on.checked = !rule.form.off;
    on.setAttribute("aria-label", `${rule.name} on`);
    on.addEventListener("change", () =>
      this.send({ t: "highlight_switch", name: rule.name, on: on.checked }),
    );
    const swatch = document.createElement("span");
    swatch.className = "hl-swatch";
    swatch.textContent = "Aa";
    if (rule.form.color) swatch.style.color = rule.form.color;
    if (rule.form.background) swatch.style.background = rule.form.background;
    const name = document.createElement("button");
    name.type = "button";
    name.className = "hl-name";
    name.textContent = rule.problem ? `⚠ ${rule.name}` : rule.name;
    if (rule.problem) name.title = rule.problem;
    name.addEventListener("click", () => this.#showForm(rule.name));
    row.append(on, swatch, name);
    return row;
  }

  /** The form, for the highlight called `name`, or a new one (`null`). */
  #showForm(name) {
    const rule = name === null ? null : this.rules.find((rule) => rule.name === name);
    if (name !== null && !rule) return;
    this.chosen = name;
    this.#say("");
    $("hl-list").hidden = true;
    $("hl-form").hidden = false;
    $("hl-back").hidden = false;
    $("hl-title").textContent = name === null ? "New trigger" : name;
    const form = rule ? rule.form : NEW;
    $("hl-name").value = name ?? "";
    $("hl-category").value = name === null ? "" : form.category;
    $("hl-find").value = form.find;
    $("hl-pattern").checked = form.pattern;
    $("hl-case").checked = form.case_sensitive;
    $("hl-word").checked = form.whole_word;
    for (const [color, box, input, first] of [
      [form.color, "hl-color-on", "hl-color", "#ffcc00"],
      [form.background, "hl-ground-on", "hl-ground", "#3a2a00"],
    ]) {
      // A colour written so the picker cannot show it is kept as written
      // until another is picked.
      $(box).checked = Boolean(color);
      $(input).value = hex(color) ?? first;
      if (color && hex(color) === null) $(input).dataset.kept = color;
      else delete $(input).dataset.kept;
    }
    $("hl-line").checked = form.line;
    $("hl-squelch").checked = form.squelch;
    $("hl-substitute").value = form.substitute;
    for (const [key, box, input] of [
      ["alert", "hl-alert-on", "hl-alert"],
      ["notify", "hl-notify-on", "hl-notify"],
      ["push", "hl-push-on", "hl-push"],
    ]) {
      $(box).checked = form[key] !== null;
      $(input).value = form[key] ?? "";
      $(input).disabled = form[key] === null;
    }
    $("hl-on").checked = !form.off;
    $("hl-remove").hidden = name === null;
    $("hl-send").value = (form.send ?? "").replace(/\r/g, "\n");
    this.when.set(form.when ?? null);
    const numbered = (id, value) => {
      $(id).value = value == null ? "" : String(value);
    };
    numbered("hl-rearm", form.rearm);
    $("hl-timer").value = form.timer ?? "";
    numbered("hl-seconds", form.seconds);
    $("hl-caught").value = form.caught ?? "";
    numbered("hl-times", form.times);
    $("hl-down").value = form.down ?? "";
    $("hl-list-in").value = form.list ?? "";
    for (const [key, name, seconds, clear] of [
      ["flag", "hl-flag", "hl-flag-seconds", "hl-flag-clear"],
      ["status", "hl-status", "hl-status-seconds", "hl-status-clear"],
    ]) {
      $(name).value = form[key]?.name ?? "";
      numbered(seconds, form[key]?.seconds);
      $(clear).checked = form[key]?.clear === true;
    }
    $("hl-rumble").value = form.rumble ?? "";
    $("hl-picture").value = form.picture ?? "";
    numbered("hl-cooldown", form.cooldown);
    numbered("hl-volume", form.volume);
    $("hl-speak-on").checked = form.speak != null;
    $("hl-speak").value = form.speak ?? "";
    $("hl-speak").disabled = form.speak == null;
    $("hl-characters").value = form.characters ?? "";
    $("hl-stream").value = form.stream ?? "";
    $("hl-problem").textContent = rule?.problem ? `Not used: ${rule.problem}` : "";
    $("hl-problem").hidden = !rule?.problem;
    this.#drawChoices(form.sound);
    this.#sample();
    $("highlights").scrollTop = 0;
  }

  /** The categories and sounds to choose from, the choice kept. */
  #drawChoices(sound = $("hl-sound").value) {
    const categories = $("hl-categories");
    categories.replaceChildren();
    for (const category of this.categories) {
      const option = document.createElement("option");
      option.value = category.name;
      categories.append(option);
    }
    const select = $("hl-sound");
    select.replaceChildren();
    const option = (value, label) => {
      const el = document.createElement("option");
      el.value = value;
      el.textContent = label;
      select.append(el);
    };
    option("", "None");
    for (const name of this.sounds) option(name, name);
    // A sound the folder does not have is still the highlight's.
    if (sound && !this.sounds.includes(sound)) option(sound, `${sound} (not in the sounds folder)`);
    select.value = sound || "";
  }

  /** The sample line, painted as the form paints. */
  #sample() {
    const el = $("hl-sample");
    const words = !$("hl-pattern").checked && $("hl-find").value ? $("hl-find").value : "what it finds";
    el.replaceChildren();
    const found = document.createElement("span");
    found.textContent = words;
    const color = $("hl-color-on").checked ? $("hl-color").value : "";
    const ground = $("hl-ground-on").checked ? $("hl-ground").value : "";
    const target = $("hl-line").checked ? el : found;
    el.style.color = "";
    el.style.background = "";
    target.style.color = color;
    target.style.background = ground;
    el.append("A line with ", found, " in it.");
  }

  #save() {
    const name = $("hl-name").value.trim();
    if (!name) {
      this.#say("Give the trigger a name.");
      return;
    }
    const given = (box, input) => ($(box).checked ? $(input).value.trim() : null);
    const number = (id) => {
      const value = $(id).value.trim();
      return value === "" || !Number.isFinite(Number(value)) ? null : Number(value);
    };
    const mark = (name, seconds, clear) =>
      $(name).value.trim() ? { name: $(name).value.trim(), seconds: number(seconds), clear: $(clear).checked } : null;
    const color = (box, input) => ($(box).checked ? ($(input).dataset.kept ?? $(input).value) : "");
    const form = {
      category: $("hl-category").value.trim(),
      find: $("hl-find").value,
      pattern: $("hl-pattern").checked,
      case_sensitive: $("hl-case").checked,
      whole_word: $("hl-word").checked,
      color: color("hl-color-on", "hl-color"),
      background: color("hl-ground-on", "hl-ground"),
      line: $("hl-line").checked,
      squelch: $("hl-squelch").checked,
      substitute: $("hl-substitute").value,
      sound: $("hl-sound").value,
      alert: given("hl-alert-on", "hl-alert"),
      notify: given("hl-notify-on", "hl-notify"),
      push: given("hl-push-on", "hl-push"),
      send: $("hl-send").value.replace(/\r?\n/g, "\r").replace(/\r+$/, ""),
      when: this.when.get(),
      rearm: number("hl-rearm"),
      timer: $("hl-timer").value.trim(),
      seconds: number("hl-seconds"),
      caught: $("hl-caught").value.trim(),
      times: number("hl-times"),
      down: $("hl-down").value.trim(),
      list: $("hl-list-in").value,
      flag: mark("hl-flag", "hl-flag-seconds", "hl-flag-clear"),
      status: mark("hl-status", "hl-status-seconds", "hl-status-clear"),
      rumble: $("hl-rumble").value.trim(),
      picture: $("hl-picture").value.trim(),
      cooldown: number("hl-cooldown"),
      volume: number("hl-volume"),
      speak: given("hl-speak-on", "hl-speak"),
      characters: $("hl-characters").value.trim(),
      stream: $("hl-stream").value.trim(),
      off: !$("hl-on").checked,
    };
    this.send({
      t: "highlight_save",
      was: typeof this.chosen === "string" ? this.chosen : null,
      name,
      form,
    });
  }
}
