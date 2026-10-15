// The skill trainer panel: the character's skills and goals from the
// play.net skill manager, as Hydra read it, with the goal profiles saved.
// Hydra sends it while the panel is open, again whenever it changes; Load
// and Website send goals, which Hydra reads for the trainer or offers as
// the website's link. − and + step a goal by the step chosen; Apply saves
// the goals on play.net, Reset puts them back; a profile is loaded, saved
// or deleted. Hydra does each, as the window's trainer does.

const $ = (id) => document.getElementById(id);

/** The ranks a press of − or + may move. */
const STEPS = [1, 10, 100];

/** The panel. `send(message)` sends Hydra a message. */
export class TrainerPanel {
  constructor(send) {
    this.send = send;
    this.trainer = null;
    this.step = 1;
    $("trainer-close").addEventListener("click", () => this.close());
    $("trainer-load").addEventListener("click", () => this.send({ t: "send", line: "goals" }));
    $("trainer-web").addEventListener("click", () => this.send({ t: "send", line: "goals web" }));
    $("trainer-apply").addEventListener("click", () => this.send({ t: "trainer_apply" }));
    $("trainer-reset").addEventListener("click", () => this.send({ t: "trainer_reset" }));
    const profile = (act, name) => {
      if (name.trim()) this.send({ t: "trainer_profile", act, name: name.trim() });
    };
    $("trainer-profile-load").addEventListener("click", () => profile("load", $("trainer-profiles").value));
    $("trainer-profile-delete").addEventListener("click", () => profile("delete", $("trainer-profiles").value));
    $("trainer-profile-save").addEventListener("click", () => {
      profile("save", $("trainer-profile-name").value);
      $("trainer-profile-name").value = "";
    });
    const steps = $("trainer-steps");
    for (const size of STEPS) {
      const el = document.createElement("button");
      el.type = "button";
      el.textContent = String(size);
      el.title = `− and + move ${size} rank${size === 1 ? "" : "s"} at a time`;
      el.addEventListener("click", () => {
        this.step = size;
        this.#drawSteps();
      });
      steps.append(el);
    }
    this.#drawSteps();
  }

  #drawSteps() {
    for (const el of $("trainer-steps").children) {
      el.setAttribute("aria-pressed", String(Number(el.textContent) === this.step));
    }
  }

  /** The controls, as the trainer read allows: held while busy. */
  #drawControls(trainer) {
    const read = Boolean(trainer?.sheet);
    $("trainer-controls").hidden = !read;
    if (!read) return;
    const busy = trainer.busy;
    $("trainer-apply").disabled = busy || !trainer.sheet.changed;
    $("trainer-reset").disabled = busy || !trainer.sheet.changed;
    const select = $("trainer-profiles");
    const chosen = select.value;
    select.replaceChildren();
    for (const name of trainer.profiles) {
      const option = document.createElement("option");
      option.value = name;
      option.textContent = name;
      select.append(option);
    }
    if (trainer.profiles.includes(chosen)) select.value = chosen;
    const none = !trainer.profiles.length;
    select.disabled = none;
    $("trainer-profile-load").disabled = none || busy;
    $("trainer-profile-delete").disabled = none;
  }

  get isOpen() {
    return !$("trainer").hidden;
  }

  open() {
    $("trainer").hidden = false;
    this.#draw();
    this.send({ t: "trainer", open: true });
  }

  close() {
    $("trainer").hidden = true;
    this.send({ t: "trainer", open: false });
  }

  /** A character was shown again: an open panel asks for its trainer. */
  reopened() {
    this.trainer = null;
    if (this.isOpen) {
      this.#draw();
      this.send({ t: "trainer", open: true });
    }
  }

  /** The trainer, as Hydra has it now. */
  set(trainer) {
    this.trainer = trainer;
    if (this.isOpen) this.#draw();
  }

  #draw() {
    const trainer = this.trainer;
    $("trainer-load").disabled = !trainer || trainer.busy;
    const said = $("trainer-said");
    said.textContent = trainer ? (trainer.said ?? "") : "Asking Hydra…";
    said.hidden = !said.textContent;
    this.#drawControls(trainer);
    const sheet = $("trainer-sheet");
    sheet.replaceChildren();
    if (!trainer?.sheet) return;
    const { title, physical, mental, skills } = trainer.sheet;
    const head = document.createElement("div");
    head.className = "trainer-sheet";
    const name = document.createElement("strong");
    name.textContent = title;
    head.append(name, line(physical), line(mental));
    if (trainer.profiles.length) {
      const profiles = line(`Profiles: ${trainer.profiles.join(", ")}`);
      profiles.className = "muted small";
      head.append(profiles);
    }
    sheet.append(head);
    const table = document.createElement("table");
    table.className = "trainer-table";
    const columns = document.createElement("tr");
    for (const [words, tip] of [
      ["Skill", ""],
      ["Has", "The ranks it has"],
      ["Goal", "The ranks it is to have"],
      ["", ""],
      ["Next", "What the next rank costs: physical/mental points"],
    ]) {
      const cell = document.createElement("td");
      cell.className = words === "Skill" ? "muted small" : "num muted small";
      cell.textContent = words;
      if (tip) cell.title = tip;
      columns.append(cell);
    }
    table.append(columns);
    let section = null;
    for (const skill of skills) {
      if (skill.section !== section) {
        section = skill.section;
        const row = document.createElement("tr");
        const heading = document.createElement("th");
        heading.colSpan = 5;
        heading.className = "muted small";
        heading.textContent = section;
        row.append(heading);
        table.append(row);
      }
      const row = document.createElement("tr");
      const steps = cell("", "steps");
      for (const [face, up] of [["−", false], ["+", true]]) {
        const el = document.createElement("button");
        el.type = "button";
        el.textContent = face;
        el.disabled = trainer.busy;
        el.setAttribute("aria-label", `${skill.name}: ${this.step} rank${this.step === 1 ? "" : "s"} ${up ? "more" : "less"}`);
        el.addEventListener("click", () => this.send({ t: "trainer_step", id: skill.id, up, times: this.step }));
        steps.append(el);
      }
      row.append(
        cell(skill.name),
        cell(String(skill.has), "num"),
        cell(String(skill.goal), skill.goal === skill.has ? "num" : "num goal-changed"),
        steps,
        cell(skill.cost, "num muted"),
      );
      table.append(row);
    }
    sheet.append(table);
  }
}

function line(text) {
  const el = document.createElement("div");
  el.textContent = text;
  return el;
}

function cell(text, className = "") {
  const el = document.createElement("td");
  el.textContent = text;
  if (className) el.className = className;
  return el;
}
