// The condition of a highlight, built from drop-downs: *When* on the
// page's editor. The top is a group, every one of its tests or any one; a
// test in it may be a group of its own, one level down. A file may nest
// deeper, and is kept so, shown as a group the page does not open. Each
// test may be turned over by *not*. None at all, and the highlight has no
// condition.
//
// The shape is the file's, as Hydra keeps it: `{ type, ...fields }`, the
// groups `all`, `any` and `not`.

/** Each kind of test: its id, its name, and what it starts as. */
const KINDS = [
  ["effect_active", "An effect is up", () => ({ category: "Buffs", name: "", name_match: "exact" })],
  ["effect_inactive", "An effect is not up", () => ({ category: "Buffs", name: "", name_match: "exact" })],
  ["effect_time", "An effect has seconds left", () => ({ category: "Buffs", name: "", name_match: "exact", cmp: "<", seconds: 30 })],
  ["rt_active", "Round time is running", () => ({})],
  ["ct_active", "Cast time is running", () => ({})],
  ["indicator", "A status indicator", () => ({ id: "stunned", active: true })],
  ["vital", "A vital compared", () => ({ vital: "health", cmp: "<", value: 50, unit: "percent" })],
  ["injury", "An injury", () => ({ area: "head", cmp: ">=", level: 1 })],
  ["spell_affordable", "A spell is affordable", () => ({ number: 101 })],
  ["time_of_day", "The time of day", () => ({ phase: "night" })],
  ["hand_empty", "A hand is empty", () => ({ hand: "right" })],
  ["hand_holds", "A hand holds", () => ({ hand: "right", item_type: null, name: null, name_match: "contains" })],
  ["spell_prepared", "A spell is prepared", () => ({ name: null, name_match: "exact" })],
  ["flag", "A flag is up", () => ({ name: "", active: true })],
  ["room", "The room", () => ({ name: "", name_match: "contains" })],
  ["room_holds", "The room holds an object", () => ({ name: "", name_match: "contains" })],
  ["room_spell", "A spell is laid on the room", () => ({ spell: "Breeze" })],
  ["stance", "The stance", () => ({ stance: "offensive" })],
  ["crtr_status", "A creature's status", () => ({ id: "stunned", active: true })],
];

const CATEGORIES = [["Buffs", "Buffs"], ["Debuffs", "Debuffs"], ["Cooldowns", "Cooldowns"], ["ActiveSpells", "Active spells"]];
const MATCHES = [["exact", "exactly"], ["contains", "containing"]];
const CMPS = [["<", "<"], ["<=", "≤"], [">", ">"], [">=", "≥"]];
const VITALS = [["health", "Health"], ["mana", "Mana"], ["stamina", "Stamina"], ["spirit", "Spirit"]];
const UNITS = [["percent", "%"], ["absolute", "points"]];
const PHASES = [["dawn", "Dawn"], ["day", "Day"], ["dusk", "Dusk"], ["night", "Night"]];
const HANDS = [["right", "Right hand"], ["left", "Left hand"], ["either", "Either hand"], ["spell", "Spell hand"]];
const STANCES = ["offensive", "advance", "forward", "neutral", "guarded", "defensive"].map((s) => [s, s]);

/** Whether `condition` is a group, and its tests with whether every one must hold. */
function groupOf(condition) {
  if (condition?.type === "all") return { tests: condition.conditions ?? [], every: true };
  if (condition?.type === "any") return { tests: condition.conditions ?? [], every: false };
  return null;
}

/** `test` with its *not* taken off, and whether it had one. */
function unwrapped(test) {
  if (test?.type === "not") return { inner: test.condition ?? { type: "rt_active" }, not: true };
  return { inner: test, not: false };
}

/** The editor over the element `el`. */
export class WhenEditor {
  constructor(el) {
    this.el = el;
    /** The top group's tests, each as the file keeps it, and whether every one must hold. */
    this.tests = [];
    this.every = true;
  }

  /** Show `condition`, the file's, or none. */
  set(condition) {
    const group = groupOf(condition);
    if (group) {
      this.tests = structuredClone(group.tests);
      this.every = group.every;
    } else {
      this.tests = condition ? [structuredClone(condition)] : [];
      this.every = true;
    }
    this.draw();
  }

  /** The condition as the file keeps it; `null` with no test. */
  get() {
    if (!this.tests.length) return null;
    if (this.tests.length === 1 && this.every) return structuredClone(this.tests[0]);
    return { type: this.every ? "all" : "any", conditions: structuredClone(this.tests) };
  }

  draw() {
    this.el.replaceChildren();
    const top = document.createElement("div");
    top.className = "when-head";
    top.append(this.#everySelect(this.every, (every) => (this.every = every)), " of these must hold:");
    this.el.append(top);
    const rows = document.createElement("div");
    rows.className = "when-rows";
    this.tests.forEach((test, at) => rows.append(this.#row(this.tests, at, true)));
    if (!this.tests.length) {
      const none = document.createElement("p");
      none.className = "muted small";
      none.textContent = "No condition: it acts whenever its words are found.";
      rows.append(none);
    }
    this.el.append(rows, this.#adders(this.tests, true));
  }

  #everySelect(every, onChange) {
    const select = document.createElement("select");
    for (const [value, label] of [["all", "Every one"], ["any", "Any one"]]) {
      const option = document.createElement("option");
      option.value = value;
      option.textContent = label;
      select.append(option);
    }
    select.value = every ? "all" : "any";
    select.addEventListener("change", () => {
      onChange(select.value === "all");
      this.draw();
    });
    return select;
  }

  #adders(tests, nested) {
    const row = document.createElement("div");
    row.className = "when-adders";
    const add = (text, make) => {
      const button = document.createElement("button");
      button.type = "button";
      button.textContent = text;
      button.addEventListener("click", () => {
        tests.push(make());
        this.draw();
      });
      row.append(button);
    };
    add("＋ A test", () => ({ type: "rt_active" }));
    if (nested) add("＋ A group", () => ({ type: "all", conditions: [{ type: "rt_active" }] }));
    return row;
  }

  /** One row of `tests` at `at`: a test with its fields, or a group of its own. */
  #row(tests, at, nested) {
    const row = document.createElement("div");
    row.className = "when-row";
    const { inner, not } = unwrapped(tests[at]);
    const notBox = document.createElement("label");
    notBox.className = "when-not";
    const box = document.createElement("input");
    box.type = "checkbox";
    box.checked = not;
    box.addEventListener("change", () => {
      tests[at] = box.checked ? { type: "not", condition: inner } : inner;
      this.draw();
    });
    notBox.append(box, " not");
    row.append(notBox);
    const group = groupOf(inner);
    const body = document.createElement("div");
    body.className = "when-body";
    if (group) {
      if (nested) {
        const head = document.createElement("div");
        head.className = "when-head";
        head.append(
          this.#everySelect(group.every, (every) => {
            inner.type = every ? "all" : "any";
          }),
          " of these:",
        );
        body.append(head);
        const rows = document.createElement("div");
        rows.className = "when-rows";
        group.tests.forEach((_, inner_at) => rows.append(this.#row(group.tests, inner_at, false)));
        body.append(rows, this.#adders(group.tests, false));
      } else {
        const said = document.createElement("span");
        said.className = "muted small";
        said.textContent = `A group of ${group.tests.length}, kept as it is: the page opens one level only.`;
        body.append(said);
      }
    } else {
      body.append(this.#test(inner, (next) => {
        tests[at] = not ? { type: "not", condition: next } : next;
        this.draw();
      }));
    }
    row.append(body);
    const gone = document.createElement("button");
    gone.type = "button";
    gone.className = "ghost";
    gone.textContent = "✕";
    gone.setAttribute("aria-label", "Take this away");
    gone.addEventListener("click", () => {
      tests.splice(at, 1);
      this.draw();
    });
    row.append(gone);
    return row;
  }

  /** A test: its kind, then its fields, each change given to `replace`. */
  #test(test, replace) {
    const el = document.createElement("div");
    el.className = "when-test";
    const kind = document.createElement("select");
    for (const [id, name] of KINDS) {
      const option = document.createElement("option");
      option.value = id;
      option.textContent = name;
      kind.append(option);
    }
    kind.value = KINDS.some(([id]) => id === test.type) ? test.type : "rt_active";
    kind.addEventListener("change", () => {
      const fresh = KINDS.find(([id]) => id === kind.value)[2]();
      replace({ type: kind.value, ...fresh });
    });
    el.append(kind);
    const select = (key, choices, label) => {
      const s = document.createElement("select");
      s.setAttribute("aria-label", label);
      for (const [value, name] of choices) {
        const option = document.createElement("option");
        option.value = value;
        option.textContent = name;
        s.append(option);
      }
      s.value = String(test[key]);
      s.addEventListener("change", () => (test[key] = s.value));
      el.append(s);
    };
    const text = (key, hint, nullable = false) => {
      const input = document.createElement("input");
      input.type = "text";
      input.placeholder = hint;
      input.value = test[key] ?? "";
      input.autocomplete = "off";
      input.autocapitalize = "off";
      input.spellcheck = false;
      input.addEventListener("input", () => {
        test[key] = nullable && !input.value.trim() ? null : input.value;
      });
      el.append(input);
    };
    const number = (key, label, min = 0) => {
      const input = document.createElement("input");
      input.type = "number";
      input.min = String(min);
      input.value = String(test[key] ?? 0);
      input.setAttribute("aria-label", label);
      input.addEventListener("input", () => (test[key] = Number(input.value) || 0));
      el.append(input);
    };
    const active = () => {
      const s = document.createElement("select");
      for (const [value, name] of [["true", "is on"], ["false", "is off"]]) {
        const option = document.createElement("option");
        option.value = value;
        option.textContent = name;
        s.append(option);
      }
      s.value = String(test.active !== false);
      s.addEventListener("change", () => (test.active = s.value === "true"));
      el.append(s);
    };
    switch (test.type) {
      case "effect_active":
      case "effect_inactive":
        select("category", CATEGORIES, "Which list");
        select("name_match", MATCHES, "How the name matches");
        text("name", "Effect's name");
        break;
      case "effect_time":
        select("category", CATEGORIES, "Which list");
        select("name_match", MATCHES, "How the name matches");
        text("name", "Effect's name");
        select("cmp", CMPS, "Compared");
        number("seconds", "Seconds");
        break;
      case "indicator":
      case "crtr_status":
        text("id", "stunned, hidden, webbed…");
        active();
        break;
      case "vital":
        select("vital", VITALS, "Which vital");
        select("cmp", CMPS, "Compared");
        number("value", "Value");
        select("unit", UNITS, "Unit");
        break;
      case "injury":
        text("area", "head, leftArm, chest…");
        select("cmp", CMPS, "Compared");
        number("level", "Level 0 to 6");
        break;
      case "spell_affordable":
        number("number", "Spell number", 1);
        break;
      case "time_of_day":
        select("phase", PHASES, "Part of the day");
        break;
      case "hand_empty":
        select("hand", HANDS, "Which hand");
        break;
      case "hand_holds":
        select("hand", HANDS, "Which hand");
        text("item_type", "Kind: weapon, gem… (any)", true);
        select("name_match", MATCHES, "How the name matches");
        text("name", "Name (any)", true);
        break;
      case "spell_prepared":
        select("name_match", MATCHES, "How the name matches");
        text("name", "Spell's name (any)", true);
        break;
      case "flag":
        text("name", "Flag's name");
        active();
        break;
      case "room":
        select("name_match", MATCHES, "How the title matches");
        text("name", "Room's title");
        break;
      case "room_spell":
        text("spell", "The spell: Breeze");
        break;
      case "room_holds":
        select("name_match", MATCHES, "How the name matches");
        text("name", "Object's name: tangleweed, a disk");
        break;
      case "stance":
        select("stance", STANCES, "Stance");
        break;
      default:
    }
    return el;
  }
}
