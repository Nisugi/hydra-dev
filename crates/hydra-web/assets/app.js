// Hydra's web page: the hub, and one character at a time.
//
// The page draws what Hydra sends and sends back what was typed or tapped;
// it decides nothing about the game. Game text is always set as text, never
// as markup. The pairing comes once in the address (#pairing=...), is kept
// in this browser, and is said first on every connection.
//
// A character is shown in one of two shapes, by the screen's width: the
// workspace, its modules in five zones the player arranges (900 pixels and
// wider), or the phone's page. Both draw from the same state, kept here as
// Hydra's messages come.

import { DesktopWorkspace } from "./workspace.js";
import { createDesktopWorkspaceStore } from "./workspace-persistence.js";
import {
  LineLog,
  Lines,
  renderCompass,
  renderConditions,
  renderEffects,
  renderHands,
  renderRoom,
  renderVitals,
  runEl,
  runsEl,
} from "./modules.js";

const PAIRING_KEY = "hydra.pairing";
const SHOWN_KEY = "hydra.shown";
const SAID_FOR_MS = 8000;
/** The streams the page shows, whose lines Hydra is asked for. */
const STREAMS = ["thoughts", "familiar"];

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
    // A private window keeps nothing: the page still works this visit.
  }
}

// The pairing: from the address the first time, then from this browser.
// The address may also name the character to show (`show=4`).
let pairing = stored(PAIRING_KEY);
{
  const match = location.hash.match(/pairing=([0-9a-f]+)/i);
  const show = location.hash.match(/show=(\d+)/);
  if (show) store(SHOWN_KEY, show[1]);
  if (match) {
    pairing = match[1];
    store(PAIRING_KEY, pairing);
  }
  if (match || show) history.replaceState(null, "", location.pathname);
}

let socket = null;
let retry = 0;
let refused = false;
const wantedAtStart = stored(SHOWN_KEY);
// The character wanted shown, by its session's number; null for the hub.
let wanted = wantedAtStart === null ? null : Number(wantedAtStart);

/** The character shown, as Hydra has told it; null on the hub. */
let play = null;

function newPlay(message) {
  return {
    id: message.id,
    name: message.name,
    game: message.game,
    lines: new Lines(),
    streams: new Map(STREAMS.map((id) => [id, new Lines(500)])),
    view: null,
  };
}

function send(message) {
  if (socket && socket.readyState === WebSocket.OPEN) {
    socket.send(JSON.stringify(message));
    return true;
  }
  return false;
}

function banner(text) {
  const el = $("banner");
  el.textContent = text || "";
  el.hidden = !text;
}

function connect() {
  if (!pairing) {
    banner("This device is not paired: open the address Hydra's hub shows, or scan its code.");
    showHub();
    return;
  }
  const scheme = location.protocol === "https:" ? "wss" : "ws";
  socket = new WebSocket(`${scheme}://${location.host}/ws`);
  socket.onopen = () => send({ t: "hello", pairing });
  socket.onmessage = (event) => {
    let message;
    try {
      message = JSON.parse(event.data);
    } catch {
      return;
    }
    heard(message);
  };
  socket.onclose = () => {
    socket = null;
    for (const [, pending] of asked) pending.reject(new Error("Hydra is not answering"));
    asked.clear();
    if (refused) return;
    const wait = Math.min(10000, 1000 * 2 ** retry);
    retry += 1;
    banner("Hydra is not answering: trying again…");
    setTimeout(connect, wait);
  };
}

function heard(message) {
  switch (message.t) {
    case "welcome":
      retry = 0;
      banner("");
      if (wanted !== null) send({ t: "attach", id: wanted });
      else showHub();
      break;
    case "refused":
      refused = true;
      store(PAIRING_KEY, null);
      banner(message.why);
      break;
    case "theme":
      for (const [name, color] of Object.entries(message.colors)) {
        document.documentElement.style.setProperty(`--t-${name}`, color);
      }
      if (message.colors.canvas) {
        document.querySelector('meta[name="theme-color"]').content = message.colors.canvas;
      }
      break;
    case "hub":
      drawHub(message);
      break;
    case "attached":
      attached(message);
      break;
    case "detached":
      say(message.why);
      wanted = null;
      store(SHOWN_KEY, null);
      showHub();
      send({ t: "hub" });
      break;
    case "lines":
      if (play) {
        play.lines.take(message.from, message.lines);
        storyLog().update(play.lines);
      }
      break;
    case "stream":
      if (play?.streams.has(message.id)) {
        const lines = play.streams.get(message.id);
        lines.take(message.from, message.lines);
        streamLogs.get(message.id)?.update(lines);
      }
      break;
    case "view":
      if (play) {
        play.view = message;
        drawView();
      }
      break;
    case "menu":
      openMenu(message.noun, message.groups);
      break;
    case "said":
      say(message.text);
      break;
    case "workspace":
      asked.get(message.ask)?.resolve(message);
      asked.delete(message.ask);
      break;
  }
}

// What Hydra answered, shown for a while where the page is.
let saidTimer = null;
function say(text) {
  for (const id of ["hub-said", "play-said"]) {
    $(id).textContent = text;
    $(id).hidden = !text;
  }
  $("desktop-said").textContent = text;
  clearTimeout(saidTimer);
  saidTimer = setTimeout(() => {
    $("hub-said").hidden = true;
    $("play-said").hidden = true;
    $("desktop-said").textContent = "";
  }, SAID_FOR_MS);
}

function tapped(link) {
  if (link.kind === "url") {
    window.open(link.href, "_blank", "noopener");
    return;
  }
  send({ t: "link", link });
}

function go(direction) {
  send({ t: "send", line: direction });
}

function button(text, onClick) {
  const el = document.createElement("button");
  el.type = "button";
  el.textContent = text;
  el.addEventListener("click", onClick);
  return el;
}

// ---- The hub. ----

function showHub() {
  play = null;
  $("play").hidden = true;
  $("desktop").hidden = true;
  document.body.classList.remove("wide-play");
  $("hub").hidden = false;
  closeMenu();
}

function gaugesEl(vitals) {
  const el = document.createElement("div");
  el.className = "vitals";
  for (const gauge of vitals) {
    const box = document.createElement("div");
    box.className = "gauge";
    const fill = document.createElement("div");
    fill.className = "fill";
    fill.style.background = `var(--t-${gauge.token})`;
    fill.style.width = `${gauge.percent ?? 0}%`;
    const label = document.createElement("div");
    label.className = "label";
    label.textContent =
      gauge.current != null && gauge.max != null
        ? `${gauge.label} ${gauge.current}/${gauge.max}`
        : gauge.percent != null
          ? `${gauge.label} ${gauge.percent}%`
          : `${gauge.label} ?`;
    box.append(fill, label);
    el.append(box);
  }
  return el;
}

function drawHub(hub) {
  const cards = $("cards");
  cards.replaceChildren();
  for (const card of hub.cards) {
    const el = document.createElement("div");
    el.className = "card";
    const top = document.createElement("div");
    top.className = "top";
    const name = document.createElement("span");
    name.className = "name";
    name.textContent = card.name;
    const state = document.createElement("span");
    state.className = "small";
    state.style.color = `var(--t-${card.state_token})`;
    state.textContent = `${card.game} · ${card.state}`;
    top.append(name, state);
    const room = document.createElement("div");
    room.className = "room";
    room.textContent = card.room || "";
    const actions = document.createElement("div");
    actions.className = "actions";
    if (card.closed) {
      actions.append(
        button("Reconnect", () => send({ t: "reconnect", id: card.id })),
        button("Remove", () => send({ t: "remove", id: card.id })),
      );
    } else {
      const playButton = button("Play", () => send({ t: "attach", id: card.id }));
      playButton.classList.add("play");
      actions.append(playButton);
    }
    el.append(top, gaugesEl(card.vitals), room, actions);
    cards.append(el);
  }
  $("no-cards").hidden = hub.cards.length > 0;
  const offered = $("offered");
  offered.replaceChildren();
  for (const name of hub.offered) {
    offered.append(button(`Launch ${name}`, () => send({ t: "launch", name })));
  }
  $("no-offered").hidden = hub.offered.length > 0;
  if (hub.said) say(hub.said);
}

// ---- The workspace's saving, over the socket. ----

/** Requests asked of Hydra and not yet answered, by number. */
const asked = new Map();
let asks = 0;

/** A `fetch` for the workspace's store: its requests asked over the socket. */
function socketFetch(_endpoint, { method, body } = {}) {
  return new Promise((resolve, reject) => {
    const ask = ++asks;
    if (!send({ t: "workspace", ask, method, body: body ?? null })) {
      reject(new Error("Hydra is not answering"));
      return;
    }
    asked.set(ask, {
      resolve: (answer) =>
        resolve({
          status: answer.status,
          ok: answer.status >= 200 && answer.status < 300,
          text: async () => answer.body ?? "",
        }),
      reject,
    });
  });
}

let localStore = null;
try {
  localStore = window.localStorage;
} catch {
  // A private window: the workspace is kept with Hydra alone.
}

const workspace = new DesktopWorkspace($("desktop"), {
  storage: createDesktopWorkspaceStore({
    localStorage: localStore,
    fetchImpl: socketFetch,
    token: () => "paired",
  }),
  // A stream whose module shows is left out of the story, as the game's
  // own window for it would be open.
  onLayoutChange(snapshot) {
    const shown = new Set(
      Object.values(snapshot.zones).flatMap((zone) => zone.modules.map((entry) => entry.id)),
    );
    for (const id of STREAMS) {
      $("workspace").classList.toggle(`shows-${id}`, shown.has(id));
    }
  },
});

const desktopStory = new LineLog($("story-output"), tapped, (bottom) => {
  $("story-bottom").hidden = bottom;
});
const phoneStory = new LineLog($("story"), tapped, (bottom) => {
  $("bottom").hidden = bottom;
});
const streamLogs = new Map(
  STREAMS.map((id) => [id, new LineLog($(`${id}-output`), tapped)]),
);

function storyLog() {
  return wide() ? desktopStory : phoneStory;
}

function register(id, slices, render) {
  workspace.register({ id, slices, render: (_state, context) => render(context.body) });
}

register("story", ["reset"], () => desktopStory.fill(play.lines));
for (const id of STREAMS) {
  register(id, ["reset"], () => streamLogs.get(id).fill(play.streams.get(id)));
}
register("room", ["view"], (body) => renderRoom(body, play.view?.room, { tapped, go }));
register("compass", ["view"], (body) => renderCompass(body, play.view?.room?.exits, go));
register("hands", ["view"], (body) => renderHands(body, play.view, tapped));
register("vitals", ["view"], (body) => renderVitals(body, play.view));
register("active-spells", ["view"], (body) =>
  renderEffects(body, play.view, ["Active Spells", "Buffs", "Debuffs"], "No active spells"),
);
register("cooldowns", ["view"], (body) =>
  renderEffects(body, play.view, ["Cooldowns"], "No cooldowns"),
);
register("conditions", ["view"], (body) => renderConditions(body, play.view));

// ---- One character. ----

const wideScreen = window.matchMedia("(min-width: 900px)");

function wide() {
  return wideScreen.matches;
}

function attached(message) {
  play = newPlay(message);
  wanted = message.id;
  store(SHOWN_KEY, String(message.id));
  send({ t: "streams", ids: STREAMS });
  $("name").textContent = message.name;
  $("desktop-name").textContent = `${message.name} · ${message.game}`;
  workspace.setCharacter(`${message.game}:${message.name}`);
  showShape();
}

/** Show the character in the shape the screen is wide enough for. */
function showShape() {
  if (!play) return;
  $("hub").hidden = true;
  const desktop = wide();
  $("desktop").hidden = !desktop;
  $("play").hidden = desktop;
  document.body.classList.toggle("wide-play", desktop);
  if (desktop) {
    workspace.render(play, null);
  } else {
    phoneStory.fill(play.lines);
  }
  drawView();
}

wideScreen.addEventListener("change", showShape);

function drawView() {
  const view = play?.view;
  if (!view) return;
  if (wide()) {
    $("desktop-state").textContent = view.state;
    $("desktop-state").dataset.state = view.state === "Connected" ? "connected" : "";
    workspace.render(play, ["view"]);
    return;
  }
  $("state").textContent = view.state;
  $("state").style.color = `var(--t-${view.state_token})`;
  $("vitals").replaceWith(Object.assign(gaugesEl(view.vitals), { id: "vitals" }));
  const clocks = $("clocks");
  clocks.replaceChildren();
  if (view.roundtime) {
    const rt = document.createElement("span");
    rt.className = "rt";
    rt.textContent = `RT ${view.roundtime}`;
    clocks.append(rt);
  }
  if (view.casttime) {
    const ct = document.createElement("span");
    ct.className = "ct";
    ct.textContent = `CT ${view.casttime}`;
    clocks.append(ct);
  }
  const hands = $("hands");
  hands.replaceChildren();
  for (const [label, held] of [["L", view.left], ["R", view.right]]) {
    const hand = document.createElement("span");
    hand.className = "hand";
    hand.append(`${label}: `);
    if (held) hand.append(runsEl(held, tapped));
    else hand.append("?");
    hands.append(hand);
  }
  drawPhoneRoom(view.room);
}

function drawPhoneRoom(room) {
  const el = $("room");
  el.replaceChildren();
  if (room.title) {
    const title = document.createElement("div");
    title.className = "title";
    title.textContent = room.title;
    el.append(title);
  }
  if (room.description.length) el.append(runsEl(room.description, tapped, "p"));
  for (const [label, items] of [
    ["Creatures", room.creatures],
    ["You also see", room.objects],
    ["Also here", room.players],
  ]) {
    if (!items.length) continue;
    const p = document.createElement("p");
    p.append(`${label}: `);
    items.forEach((item, at) => {
      if (at) p.append(", ");
      p.append(runEl(item, tapped));
    });
    el.append(p);
  }
  if (room.exits) {
    const exits = document.createElement("div");
    exits.className = "exits";
    for (const exit of room.exits) exits.append(button(exit, () => go(exit)));
    if (!room.exits.length) exits.append("No obvious exits.");
    el.append(exits);
  }
}

// ---- The object menu. ----

function openMenu(noun, groups) {
  $("sheet-title").textContent = noun;
  const entries = $("sheet-entries");
  entries.replaceChildren();
  let firstGroup = true;
  for (const group of groups) {
    const holder = group.under.length ? document.createElement("details") : entries;
    if (group.under.length) {
      const summary = document.createElement("summary");
      summary.textContent = group.under.join(" › ");
      holder.append(summary);
      entries.append(holder);
    } else if (!firstGroup) {
      entries.append(document.createElement("hr"));
    }
    firstGroup = false;
    for (const entry of group.entries) {
      const el = button(entry.label, () => {
        closeMenu();
        send({ t: "choose", command: entry.command });
      });
      el.className = "entry";
      el.disabled = !entry.command;
      holder.append(el);
    }
  }
  $("sheet").hidden = false;
}

function closeMenu() {
  $("sheet").hidden = true;
}

// ---- What the player does. ----

const typed = [];
let typedAt = 0;

/** Send what `input` holds, kept for Up and Down. */
function sendTyped(input, log) {
  const line = input.value;
  if (!line.trim()) return;
  send({ t: "send", line });
  if (typed[typed.length - 1] !== line) typed.push(line);
  if (typed.length > 100) typed.shift();
  typedAt = typed.length;
  input.value = "";
  log.toBottom();
}

/** Up and Down in `input` walk what was typed. */
function walkTyped(input) {
  input.addEventListener("keydown", (event) => {
    if (event.key !== "ArrowUp" && event.key !== "ArrowDown") return;
    event.preventDefault();
    typedAt = Math.max(0, Math.min(typed.length, typedAt + (event.key === "ArrowUp" ? -1 : 1)));
    input.value = typed[typedAt] ?? "";
  });
}

$("input").addEventListener("submit", (event) => {
  event.preventDefault();
  sendTyped($("line"), phoneStory);
});
$("command-form").addEventListener("submit", (event) => {
  event.preventDefault();
  sendTyped($("command-input"), desktopStory);
});
walkTyped($("line"));
walkTyped($("command-input"));

function backToHub() {
  wanted = null;
  store(SHOWN_KEY, null);
  showHub();
  send({ t: "hub" });
}

$("back").addEventListener("click", backToHub);
$("desktop-back").addEventListener("click", backToHub);

$("room-toggle").addEventListener("click", () => {
  const room = $("room");
  room.hidden = !room.hidden;
  $("room-toggle").setAttribute("aria-expanded", String(!room.hidden));
});

$("bottom").addEventListener("click", () => phoneStory.toBottom());
$("story-bottom").addEventListener("click", () => desktopStory.toBottom());

$("sheet").addEventListener("click", (event) => {
  if (event.target === $("sheet")) closeMenu();
});
$("sheet-close").addEventListener("click", closeMenu);

window.addEventListener("pagehide", () => workspace.flush());

connect();
