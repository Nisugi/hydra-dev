// The skill trainer panel: the character's skills and goals from the
// play.net skill manager, as Hydra read it, with the goal profiles saved.
// Hydra sends it while the panel is open, again whenever it changes; Load
// and Website send goals, which Hydra reads for the trainer or offers as
// the website's link.

const $ = (id) => document.getElementById(id);

/** The panel. `send(message)` sends Hydra a message. */
export class TrainerPanel {
  constructor(send) {
    this.send = send;
    this.trainer = null;
    $("trainer-close").addEventListener("click", () => this.close());
    $("trainer-load").addEventListener("click", () => this.send({ t: "send", line: "goals" }));
    $("trainer-web").addEventListener("click", () => this.send({ t: "send", line: "goals web" }));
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
        heading.colSpan = 4;
        heading.className = "muted small";
        heading.textContent = section;
        row.append(heading);
        table.append(row);
      }
      const row = document.createElement("tr");
      row.append(
        cell(skill.name),
        cell(String(skill.has), "num"),
        cell(String(skill.goal), skill.goal === skill.has ? "num" : "num goal-changed"),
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
