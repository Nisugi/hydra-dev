// The tasks panel: the bounty, in brief and as the game last said it, and
// the objectives the game has stated. Hydra sends them while the panel is
// open, again whenever they change.

import { lineEl } from "./modules.js";

const $ = (id) => document.getElementById(id);

/**
 * The panel. `send(message)` sends Hydra a message; `tapped(link)` acts on
 * a link, as the story's are.
 */
export class TasksPanel {
  constructor(send, tapped) {
    this.send = send;
    this.tapped = tapped;
    this.tasks = null;
    $("tasks-close").addEventListener("click", () => this.close());
    $("tasks-ask").addEventListener("click", () => this.send({ t: "send", line: "bounty" }));
  }

  get isOpen() {
    return !$("tasks").hidden;
  }

  open() {
    $("tasks").hidden = false;
    this.#draw();
    this.send({ t: "tasks", open: true });
  }

  close() {
    $("tasks").hidden = true;
    this.send({ t: "tasks", open: false });
  }

  /** A character was shown again: an open panel asks for its tasks. */
  reopened() {
    this.tasks = null;
    if (this.isOpen) {
      this.#draw();
      this.send({ t: "tasks", open: true });
    }
  }

  /** The tasks, as Hydra has them now. */
  set(tasks) {
    this.tasks = tasks;
    if (this.isOpen) this.#draw();
  }

  #draw() {
    const tasks = this.tasks;
    const brief = $("tasks-brief");
    brief.replaceChildren();
    for (const line of tasks?.brief ?? []) {
      const el = document.createElement("div");
      el.textContent = line;
      brief.append(el);
    }
    brief.hidden = !tasks?.brief.length;
    const bounty = $("tasks-bounty");
    bounty.replaceChildren();
    for (const line of tasks?.bounty ?? []) bounty.append(lineEl(line, this.tapped));
    if (!tasks?.bounty.length) {
      bounty.append(note(tasks ? "The game has not said a bounty yet: Bounty asks it." : "Asking Hydra…"));
    }
    const objectives = $("tasks-objectives");
    objectives.replaceChildren();
    if (!tasks?.objectives) {
      objectives.append(note("Objectives unknown"));
      return;
    }
    if (tasks.objectives.length === 0) objectives.append(note("No objectives"));
    for (const objective of tasks.objectives) {
      const card = document.createElement("div");
      card.className = "task-card";
      const name = document.createElement("strong");
      name.textContent = objective.name;
      const said = [objective.kind, objective.location, objective.state].filter(Boolean).join(" · ");
      const about = document.createElement("div");
      about.className = "muted small";
      about.textContent = said;
      card.append(name, about);
      if (objective.description) {
        const description = document.createElement("p");
        description.className = "task-description";
        description.textContent = objective.description;
        card.append(description);
      }
      objectives.append(card);
    }
  }
}

function note(text) {
  const el = document.createElement("p");
  el.className = "muted";
  el.textContent = text;
  return el;
}
