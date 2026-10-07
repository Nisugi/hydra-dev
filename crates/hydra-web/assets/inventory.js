// The inventory panel: the whole tree the game's inventory manager gave,
// as the window's Inventory panel shows it. Four tabs: Containers (the
// hands, the containers worn, what is at the feet and what is reserved),
// Worn (what is worn that holds nothing), Room, and Item (an item's
// detail). A name is a link to the item, as in the story; ⋯ offers what
// can be done with it, which Hydra makes into the line it sends. Focus
// shows one container alone, everything within it by name.

import { runEl } from "./modules.js";

const $ = (id) => document.getElementById(id);

const TABS = [
  ["containers", "Containers"],
  ["worn", "Worn"],
  ["room", "Room"],
  ["item", "Item"],
];

/**
 * The panel. `send(message)` sends Hydra a message; `tapped(link)` acts on
 * a link, as the story's are.
 */
export class InventoryPanel {
  constructor(send, tapped) {
    this.send = send;
    this.tapped = tapped;
    this.tree = null;
    this.tab = "containers";
    this.focus = null;
    this.expanded = new Set();
    $("inv-close").addEventListener("click", () => this.close());
    $("inv-refresh").addEventListener("click", () => this.send({ t: "inventory_refresh" }));
    const tabs = $("inv-tabs");
    for (const [id, label] of TABS) {
      const tab = document.createElement("button");
      tab.type = "button";
      tab.className = "chip";
      tab.dataset.tab = id;
      tab.textContent = label;
      tab.addEventListener("click", () => {
        this.tab = id;
        this.focus = null;
        this.#draw();
      });
      tabs.append(tab);
    }
  }

  get isOpen() {
    return !$("inventory").hidden;
  }

  open() {
    $("inventory").hidden = false;
    this.#draw();
    this.send({ t: "inventory", open: true });
  }

  close() {
    $("inventory").hidden = true;
    this.send({ t: "inventory", open: false });
  }

  /** A character was shown again: an open panel asks for its inventory. */
  reopened() {
    this.tree = null;
    this.focus = null;
    if (this.isOpen) {
      this.#draw();
      this.send({ t: "inventory", open: true });
    }
  }

  /** The inventory, as Hydra has it now. */
  set(tree) {
    this.tree = tree;
    if (this.isOpen) this.#draw();
  }

  #draw() {
    for (const tab of $("inv-tabs").children) {
      tab.setAttribute("aria-pressed", String(tab.dataset.tab === this.tab));
    }
    const body = $("inv-body");
    body.replaceChildren();
    const tree = this.tree;
    $("inv-summary").textContent = tree ? tree.summary : "Asking Hydra…";
    if (!tree?.known) return;
    this.items = new Map(tree.items.map((item) => [item.id, item]));
    if (this.tab === "item") this.#itemTab(body);
    else if (this.focus && this.items.has(this.focus)) this.#focused(body);
    else this.#groups(body);
  }

  #groups(body) {
    const tree = this.tree;
    const groups = tree.groups.filter((group) => group.tab === this.tab);
    if (this.tab === "room" && tree.room_left) {
      body.append(note("Room items are from another room: Refresh here to load them."));
      return;
    }
    if (groups.length === 0) {
      body.append(note("Nothing here."));
      return;
    }
    for (const group of groups) {
      if (this.tab !== "worn") {
        const heading = document.createElement("h2");
        heading.textContent = group.heading;
        body.append(heading);
      }
      for (const id of group.ids) this.#node(body, this.items.get(id), 0);
    }
  }

  /** An item, and when it is an opened container, all it holds. */
  #node(into, item, depth) {
    if (!item) return;
    const open = this.expanded.has(item.id);
    into.append(this.#row(item, depth, open, null));
    if (!item.container || !open) return;
    for (const inside of this.tree.items) {
      if (inside.parent === item.id) this.#node(into, inside, depth + 1);
    }
  }

  /** An item's row: a fold for a container, its link, its columns, ⋯. */
  #row(item, depth, open, holder) {
    const row = document.createElement("div");
    row.className = "inv-row";
    row.style.paddingLeft = `${depth * 16}px`;
    const fold = document.createElement("button");
    fold.type = "button";
    fold.className = "inv-fold";
    if (item.container && holder === null) {
      fold.textContent = open ? "▾" : "▸";
      fold.setAttribute("aria-label", `${open ? "Close" : "Open"} ${item.name.text}`);
      fold.addEventListener("click", () => {
        if (this.expanded.has(item.id)) this.expanded.delete(item.id);
        else this.expanded.add(item.id);
        this.#draw();
      });
    } else {
      fold.disabled = true;
      fold.setAttribute("aria-hidden", "true");
    }
    const name = document.createElement("span");
    name.className = "inv-name";
    name.append(runEl(item.name, this.tapped));
    if (holder) {
      const within = document.createElement("span");
      within.className = "muted small";
      within.textContent = ` · in ${holder}`;
      name.append(within);
    }
    const count = document.createElement("span");
    count.className = "inv-count";
    count.textContent = item.count ?? "";
    const pounds = document.createElement("span");
    pounds.className = `inv-pounds ${item.fill ?? ""}`;
    pounds.textContent = item.pounds;
    row.append(fold, name, count, pounds);
    if (item.acts.length) {
      const more = document.createElement("button");
      more.type = "button";
      more.className = "inv-more";
      more.textContent = "⋯";
      more.setAttribute("aria-label", `What to do with ${item.name.text}`);
      more.addEventListener("click", () => this.#menu(item));
      row.append(more);
    }
    return row;
  }

  /** The focused container alone: everything within it, by noun. */
  #focused(body) {
    const bag = this.items.get(this.focus);
    const back = document.createElement("button");
    back.type = "button";
    back.className = "entry";
    back.textContent = "◀ All containers";
    back.addEventListener("click", () => {
      this.focus = null;
      this.#draw();
    });
    body.append(back);
    const within = [];
    const gather = (id) => {
      for (const item of this.tree.items) {
        if (item.parent === id) {
          within.push(item);
          gather(item.id);
        }
      }
    };
    gather(bag.id);
    within.sort((a, b) =>
      a.noun.toLowerCase().localeCompare(b.noun.toLowerCase()) ||
      a.name.text.toLowerCase().localeCompare(b.name.text.toLowerCase()),
    );
    const [count, pounds] = bag.within ?? [within.length, 0];
    const heading = document.createElement("h2");
    heading.textContent = `${bag.name.text} — ${count} items · ${pounds} lb`;
    body.append(heading);
    for (const item of within) {
      const holder = item.parent === bag.id ? null : this.items.get(item.parent)?.name.text ?? null;
      body.append(this.#row(item, 0, false, holder ?? ""));
    }
  }

  #itemTab(body) {
    const item = this.tree.item;
    if (!item) {
      body.append(note("Inspect an item from its ⋯ to see it here."));
      return;
    }
    const heading = document.createElement("h2");
    heading.textContent = item.name;
    body.append(heading);
    if (!item.sections) {
      body.append(note("Asked for: its detail comes when the game answers."));
      return;
    }
    if (item.sections.length === 0) {
      body.append(note("Nothing further to see."));
      return;
    }
    for (const [command, text] of item.sections) {
      const label = document.createElement("div");
      label.className = "inv-section muted small";
      label.textContent = command.toUpperCase();
      const said = document.createElement("p");
      said.className = "inv-detail";
      said.textContent = text;
      body.append(label, said);
    }
  }

  /** An item's menu, in the sheet: its acts, and Focus for a container. */
  #menu(item) {
    $("sheet-title").textContent = item.name.text;
    const entries = $("sheet-entries");
    entries.replaceChildren();
    const entry = (label, onClick) => {
      const el = document.createElement("button");
      el.type = "button";
      el.className = "entry";
      el.textContent = label;
      el.addEventListener("click", () => {
        $("sheet").hidden = true;
        onClick();
      });
      entries.append(el);
    };
    for (const act of item.acts) {
      if (item.container && (act.act === "open" || act.act === "close")) {
        entry("Focus", () => {
          this.focus = item.id;
          this.tab = "containers";
          this.#draw();
        });
      }
      entry(act.label, () => {
        if (act.act === "inspect") this.tab = "item";
        this.send({ t: "inventory_act", id: item.id, act: act.act });
        this.#draw();
      });
    }
    $("sheet").hidden = false;
  }
}

function note(text) {
  const el = document.createElement("p");
  el.className = "muted";
  el.textContent = text;
  return el;
}
