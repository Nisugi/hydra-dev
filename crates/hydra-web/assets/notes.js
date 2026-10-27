// The notes panel: every note the player keeps, by the character that
// wrote each, the one chosen shown beside the list and edited in place.
// Hydra sends them while the panel is open, again whenever they change. A
// clipped line's links are taps, as the story's are.
import { runsEl } from "./modules.js";

const $ = (id) => document.getElementById(id);

/**
 * The panel. `send(message)` sends Hydra a message; `tapped(link)` acts on
 * a link, as the story's are.
 */
export class NotesPanel {
  constructor(send, tapped) {
    this.send = send;
    this.tapped = tapped;
    this.notes = null;
    this.chosen = null;
    this.editing = false;
    $("notes-close").addEventListener("click", () => this.close());
    $("notes-new").addEventListener("click", () => this.#make());
    $("notes-new-name").addEventListener("keydown", (event) => {
      if (event.key === "Enter") {
        event.preventDefault();
        this.#make();
      }
    });
    $("notes-edit").addEventListener("click", () => {
      this.editing = !this.editing;
      this.#draw();
    });
    $("notes-save").addEventListener("click", () => this.#save());
    $("notes-forget").addEventListener("click", () => this.#forget());
  }

  get isOpen() {
    return !$("notes").hidden;
  }

  open() {
    $("notes").hidden = false;
    this.#draw();
    this.send({ t: "notes", open: true });
  }

  close() {
    $("notes").hidden = true;
    this.editing = false;
    this.send({ t: "notes", open: false });
  }

  /** A character was shown again: an open panel asks for the notes. */
  reopened() {
    this.notes = null;
    if (this.isOpen) {
      this.#draw();
      this.send({ t: "notes", open: true });
    }
  }

  /** The notes, as Hydra has them now. */
  set(notes) {
    this.notes = notes;
    if (this.isOpen) this.#draw();
  }

  #current() {
    if (!this.chosen || !this.notes) return null;
    return this.notes.notes.find((note) => note.who === this.chosen.who && note.name === this.chosen.name) ?? null;
  }

  #make() {
    const field = $("notes-new-name");
    const name = field.value.trim();
    if (!name || /\s/.test(name)) return;
    this.send({ t: "note_new", name });
    field.value = "";
    this.chosen = { who: null, name };
    this.editing = true;
  }

  #save() {
    const note = this.#current();
    if (!note) return;
    const text = $("notes-text").value;
    if (text !== note.text) this.send({ t: "note_write", who: note.who, name: note.name, text });
    this.editing = false;
    this.#draw();
  }

  #forget() {
    const note = this.#current();
    if (!note) return;
    this.send({ t: "note_forget", who: note.who, name: note.name });
    this.chosen = null;
    this.editing = false;
    this.#draw();
  }

  #draw() {
    const list = $("notes-list");
    list.replaceChildren();
    const notes = this.notes?.notes ?? [];
    if (this.notes?.problem) list.append(muted(this.notes.problem));
    // A note just made under no known writer: chosen once it arrives.
    if (this.chosen && this.chosen.who === null) {
      const made = notes.find((note) => note.name === this.chosen.name);
      if (made) this.chosen = { who: made.who, name: made.name };
    }
    let writer = null;
    for (const note of notes) {
      if (note.character !== writer) {
        writer = note.character;
        const head = document.createElement("div");
        head.className = "notes-writer";
        head.textContent = writer;
        list.append(head);
      }
      const button = document.createElement("button");
      button.type = "button";
      button.className = "notes-name";
      const is = this.chosen?.who === note.who && this.chosen?.name === note.name;
      if (is) button.classList.add("chosen");
      button.textContent = note.name;
      button.title = note.text.split("\n")[0] ?? "";
      button.addEventListener("click", () => {
        this.chosen = { who: note.who, name: note.name };
        this.editing = false;
        this.#draw();
      });
      list.append(button);
    }
    if (!notes.length) list.append(muted(this.notes ? "No notes yet." : "Asking Hydra…"));

    const note = this.#current();
    const head = $("notes-head");
    const body = $("notes-body");
    const text = $("notes-text");
    body.replaceChildren();
    $("notes-edit").hidden = !note;
    $("notes-save").hidden = !note || !this.editing;
    $("notes-forget").hidden = !note;
    text.hidden = !note || !this.editing;
    if (!note) {
      head.textContent = "";
      body.append(muted("Choose a note, or type a name for a new one."));
      return;
    }
    head.textContent = `${note.name} (${note.character}, ${note.changed})`;
    $("notes-edit").textContent = this.editing ? "Cancel" : "Edit";
    if (this.editing) {
      if (document.activeElement !== text) text.value = note.text;
      return;
    }
    for (const line of note.lines) {
      const el = runsEl(line, this.tapped, "div");
      el.className = "notes-line";
      body.append(el);
    }
    if (!note.lines.length) body.append(muted("Nothing written yet."));
  }
}

function muted(text) {
  const el = document.createElement("p");
  el.className = "muted";
  el.textContent = text;
  return el;
}
