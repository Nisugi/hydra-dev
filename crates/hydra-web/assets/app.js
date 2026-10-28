// Hydra's web page: the hub, and one character at a time.
//
// The page draws what Hydra sends and sends back what was typed or tapped;
// it decides nothing about the game. Game text is always set as text, never
// as markup. The pairing comes once in the address (#pairing=...), is kept
// in this browser, and is said first on every connection.
//
// In the HydraFE app the address also says `app=1`. The app keeps its
// connections -- each computer running Hydra it knows, with its pairing --
// and loads the page with them; the page offers the way back to that list
// as a link the app catches, `hydra://hydras`.
//
// A character is shown in one of three shapes: the wide layout, its modules
// in five zones the player arranges; the side column, the phone's page with
// its status drawer kept open beside the story; or the phone's page. By the
// screen's width unless the device chose one (Settings): 900 pixels and wider
// the wide layout, 600 the side column. All draw from the same state, kept
// here as Hydra's messages come.

import { WideLayout } from "./wide.js";
import { createLayoutStore } from "./layout-store.js";
import {
  LineLog,
  Lines,
  renderCompass,
  renderConditions,
  renderEffects,
  renderHands,
  renderHotbars,
  renderInjuries,
  renderMerchants,
  renderSpells,
  renderRoom,
  renderVitals,
  wearPrompt,
} from "./modules.js";
import { Phone, gauges } from "./phone.js";
import { TouchWheel } from "./wheel.js";
import { Settings, chosenTheme, keepUi, panels, streams, ui, wearTextSize, wearUi } from "./settings.js";
import { Buttons } from "./buttons.js";
import { WheelEditor } from "./wheel-editor.js";
import { read, where, write } from "./store.js";
import { HighlightEditor, offerSelection } from "./highlights.js";
import { InventoryPanel } from "./inventory.js";
import { TasksPanel } from "./tasks.js";
import { NotesPanel } from "./notes.js";
import { TrainerPanel } from "./trainer.js";

const PAIRING_KEY = "hydra.pairing";
/** Kept for the visit only, so a reload in the app is still in the app. */
const APP_KEY = "hydra.app";
/** The app's list of connections, where a hub's code is scanned. */
const HYDRAS = "hydra://hydras";
/** Away this long, the connection is not trusted: the page connects again. */
const AWAY_MS = 5000;
/** Said in the app when this computer's Hydra does not know the phone. */
const NOT_PAIRED_IN_APP = "This phone is not paired with this computer: scan its hub's code from Connections.";
const SHOWN_KEY = "hydra.shown";
const SHAPE_KEY = "hydra.shape";
/** The shapes a device can choose, and what View calls each. */
const SHAPES = [
  ["auto", "Fit the screen"],
  ["phone", "Phone"],
  ["medium", "Side column"],
  ["wide", "Wide"],
];
const SAID_FOR_MS = 8000;
/** The streams the page shows, whose lines Hydra is asked for. */
/** The streams the wide layout has modules for. */
const STREAMS = ["thoughts", "familiar"];
/** The streams Hydra lists for the character shown, `[{ id, name }]`. */
let known = [];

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
// The address may also name the character to show (`show=4`), say the
// HydraFE app holds the page (`app=1`), and name a character to open by
// its game and name (`open=GS3:Nisugi`): a push to phone tapped.
let pairing = stored(PAIRING_KEY);
let inApp = visitStored(APP_KEY) === "1";
let opening = null;
{
  const match = location.hash.match(/pairing=([0-9a-f]+)/i);
  const show = location.hash.match(/show=(\d+)/);
  const open = location.hash.match(/open=([^&]+)/);
  const app = /(?:^#|&)app=1(?:&|$)/.test(location.hash);
  if (show) store(SHOWN_KEY, show[1]);
  if (open) opening = decodeURIComponent(open[1]).toLowerCase();
  if (match) {
    pairing = match[1];
    store(PAIRING_KEY, pairing);
  }
  if (app) {
    inApp = true;
    visitStore(APP_KEY, "1");
  }
  if (match || show || open || app) history.replaceState(null, "", location.pathname);
}

// In the app the page is the screen's width, whatever sticks out: without
// this a wide part makes WebKit lay the page out wider than the screen,
// and the header's right-hand buttons run off it.
if (inApp) {
  document
    .querySelector('meta[name="viewport"]')
    ?.setAttribute(
      "content",
      "width=device-width, initial-scale=1, minimum-scale=1, maximum-scale=1, viewport-fit=cover, interactive-widget=resizes-content",
    );
}

function visitStored(key) {
  try {
    return sessionStorage.getItem(key);
  } catch {
    return null;
  }
}

function visitStore(key, value) {
  try {
    sessionStorage.setItem(key, value);
  } catch {
    // Kept nowhere: the page still knows for as long as it is open.
  }
}

// The login form's account and password, held while the form is in use
// and never kept: the password goes to Hydra, which keeps it on this
// device when asked to, once the game has proved it.
let loginTyped = null;

let socket = null;
let retry = 0;
let retryTimer = null;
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
    lines: new Lines(message.story_lines ?? 1000),
    // How many of each stream's lines are kept, as the character's settings say.
    streamLines: message.stream_lines ?? 500,
    streams: new Map(),
    view: null,
    hotbars: null,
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
  clearTimeout(retryTimer);
  retryTimer = null;
  if (!pairing) {
    banner(
      inApp
        ? NOT_PAIRED_IN_APP
        : "This device is not paired: open the address Hydra's hub shows, or scan its code.",
    );
    showHub();
    return;
  }
  const scheme = location.protocol === "https:" ? "wss" : "ws";
  // Only this connection's own events are heard: one let go of for a new
  // one ends unheard.
  const mine = new WebSocket(`${scheme}://${location.host}/ws`);
  socket = mine;
  mine.onopen = () => {
    if (socket === mine) send({ t: "hello", pairing });
  };
  mine.onmessage = (event) => {
    if (socket !== mine) return;
    let message;
    try {
      message = JSON.parse(event.data);
    } catch {
      return;
    }
    heard(message);
  };
  mine.onclose = () => {
    if (socket !== mine) return;
    socket = null;
    unanswered();
    if (refused) return;
    const wait = Math.min(10000, 1000 * 2 ** retry);
    retry += 1;
    banner("Hydra is not answering: trying again…");
    retryTimer = setTimeout(connect, wait);
  };
}

/** Every question still waiting is told Hydra is not answering. */
function unanswered() {
  for (const [, pending] of asked) pending.reject(new Error("Hydra is not answering"));
  asked.clear();
}

/** Connect again at once, letting go of the connection there is. */
function reconnectNow() {
  if (refused) return;
  const old = socket;
  socket = null;
  if (old) {
    old.close();
    unanswered();
  }
  retry = 0;
  connect();
}

// A phone that put the page away may have let its connection die without a
// word, and the wait before the next try may have grown to ten seconds:
// back after a while, or with no connection, the page connects at once.
let hiddenAt = null;
// Text copied out of the story goes to Hydra too, with its links found
// again there, for `.note clip`.
document.addEventListener("copy", () => {
  const text = String(document.getSelection() ?? "");
  if (text.trim()) send({ t: "clip", text });
});

document.addEventListener("visibilitychange", () => {
  if (document.visibilityState === "hidden") {
    hiddenAt = Date.now();
    return;
  }
  const away = hiddenAt === null ? 0 : Date.now() - hiddenAt;
  hiddenAt = null;
  if (socket === null || away >= AWAY_MS) reconnectNow();
});

/** The colours the theme gives lines by their names, as `--n-<name>`. */
let namesWorn = {};

/** Wear `names`' colours, taking off those the theme no longer gives. */
function wearNames(names) {
  const style = document.documentElement.style;
  for (const name of Object.keys(namesWorn)) {
    if (!(name in names)) style.removeProperty(`--n-${name}`);
  }
  for (const [name, color] of Object.entries(names)) {
    style.setProperty(`--n-${name}`, color);
  }
  namesWorn = names;
}

function heard(message) {
  switch (message.t) {
    case "welcome":
      retry = 0;
      banner("");
      // Only a page on the device Hydra runs on logs a character in.
      $("login-part").hidden = !message.login;
      send({ t: "theme", name: chosenTheme() });
      highlighter.reopened();
      pushPair();
      if (wanted !== null && opening === null) send({ t: "attach", id: wanted });
      else showHub();
      break;
    case "refused":
      refused = true;
      store(PAIRING_KEY, null);
      banner(inApp ? NOT_PAIRED_IN_APP : message.why);
      // In the app, the hub's Connections link is the way to pair again.
      if (inApp) showHub();
      break;
    case "themes":
      settings.setThemes(message.names);
      break;
    case "theme":
      for (const [name, color] of Object.entries(message.colors)) {
        document.documentElement.style.setProperty(`--t-${name}`, color);
      }
      wearNames(message.names || {});
      wearPrompt(message.prompt);
      if (message.colors.canvas) {
        document.querySelector('meta[name="theme-color"]').content = message.colors.canvas;
      }
      break;
    case "hub":
      drawHub(message);
      openPushed(message);
      break;
    case "push_paired":
      // The app keeps which desktop this is, for the next push tapped.
      window.webkit?.messageHandlers?.hydraPush?.postMessage({ desktop: message.desktop });
      break;
    case "attached":
      attached(message);
      break;
    case "detached":
      hideAlerts();
      if (inventory.isOpen) inventory.close();
      if (tasks.isOpen) tasks.close();
      if (trainer.isOpen) trainer.close();
      if (notes.isOpen) notes.close();
      say(message.why);
      wanted = null;
      store(SHOWN_KEY, null);
      showHub();
      send({ t: "hub" });
      break;
    case "lines":
      if (play) {
        play.lines.take(message.from, message.lines);
        if (wide()) desktopStory.update(play.lines);
        else phone.lines();
      }
      break;
    case "stream":
      if (play) {
        if (!play.streams.has(message.id)) play.streams.set(message.id, new Lines(play.streamLines));
        const lines = play.streams.get(message.id);
        lines.take(message.from, message.lines);
        if (wide()) streamLogs.get(message.id)?.update(lines);
        else phone.streamed(message.id, message.lines.length);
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
    case "wheel":
      hostWheel = message.wheel ?? null;
      showWheel();
      break;
    case "hotbars":
      if (play) {
        play.hotbars = message;
        if (wide()) wideLayout.render(play, ["hotbars"]);
        else phone.hotbars();
      }
      break;
    case "said":
      say(message.text);
      break;
    case "banners":
      showAlerts(message);
      break;
    case "offer":
      offer(message.text, message.url);
      break;
    case "doll":
      if (play) play.doll = message;
      break;
    case "inventory":
      inventory.set(message);
      break;
    case "notes":
      notes.set(message);
      break;
    case "tasks":
      tasks.set(message);
      break;
    case "trainer":
      trainer.set(message);
      break;
    case "highlights":
      highlighter.set(message);
      break;
    case "highlighted":
      highlighter.done(message);
      break;
    case "highlights_text":
      synced.highlights = { text: message.text, changed: message.changed };
      if (copying === "highlights") {
        copying = null;
        write("highlights", { text: message.text });
        say("The triggers are this phone's copy now.");
      }
      settings.resync();
      break;
    case "phone":
      synced[message.kind] = { text: message.text, changed: message.changed };
      if (copying === message.kind && message.text) {
        copying = null;
        takeFromComputer(message.kind, message.text);
      }
      settings.resync();
      break;
    case "layout":
      asked.get(message.ask)?.resolve(message);
      asked.delete(message.ask);
      break;
  }
}

// What Hydra answered, shown for a while where the page is.
let saidTimer = null;

// The banners floating over the page, a highlight's alerts, as Hydra's
// Banners page says; a tap takes the ones shown away, and they are not
// shown again.
const alertsGone = new Set();
let alertsShown = { banners: [] };
const alertTimers = [];

function drawAlerts() {
  const box = $("alerts");
  const message = alertsShown;
  const showing = message.banners.filter((banner) => !alertsGone.has(banner.key));
  box.replaceChildren();
  box.hidden = showing.length === 0;
  if (box.hidden) return;
  box.dataset.across = message.across;
  box.dataset.down = message.down;
  box.style.width = `max(120px, ${Math.round(message.width * 100)}%)`;
  for (const banner of showing) {
    const strip = document.createElement("div");
    strip.className = "alert";
    strip.textContent = banner.text;
    const ground = message.ground ?? "var(--t-warning)";
    strip.style.background = `color-mix(in srgb, ${ground} ${Math.round(message.opacity * 100)}%, transparent)`;
    if (message.text) strip.style.color = message.text;
    box.append(strip);
  }
}

function showAlerts(message) {
  alertsShown = message;
  for (const timer of alertTimers.splice(0)) clearTimeout(timer);
  for (const banner of message.banners) {
    alertTimers.push(setTimeout(() => {
      alertsShown = { ...alertsShown, banners: alertsShown.banners.filter((b) => b.key !== banner.key) };
      drawAlerts();
    }, banner.left_ms));
  }
  drawAlerts();
}

function hideAlerts() {
  alertsShown = { banners: [] };
  alertsGone.clear();
  for (const timer of alertTimers.splice(0)) clearTimeout(timer);
  drawAlerts();
}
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

// A link Hydra offers, shown where its answers are: a tap opens it, as a
// page cannot unasked. It stays until the next answer.
function offer(text, url) {
  clearTimeout(saidTimer);
  for (const id of ["hub-said", "play-said", "desktop-said"]) {
    const where = $(id);
    const link = document.createElement("a");
    link.href = url;
    link.target = "_blank";
    link.rel = "noopener";
    link.textContent = `${text}: tap to open`;
    link.addEventListener("click", () => say(""));
    where.replaceChildren(link);
    where.hidden = false;
  }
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

function press(bar, button) {
  send({ t: "hotbar", bar, button });
}

function button(text, onClick) {
  const el = document.createElement("button");
  el.type = "button";
  el.textContent = text;
  el.addEventListener("click", onClick);
  return el;
}

// ---- The hub. ----

// Push to phone: in the HydraFE app, the phone's push token and sealing key
// (`window.hydraPush`, set by the app) paired with this desktop each time
// the page connects, so a token Apple changes reaches it. The app sets it
// again through `hydraPushSet` when a token comes after the page has.
function pushPair() {
  const push = window.hydraPush;
  if (!inApp || !push?.device || !push?.key) return;
  send({
    t: "push_pair",
    device: push.device,
    sandbox: Boolean(push.sandbox),
    name: push.name || "Phone",
    key: push.key,
  });
}

window.hydraPushSet = (push) => {
  window.hydraPush = push;
  pushPair();
};

// A push tapped names its character (`open=`): shown once the hub lists it.
function openPushed(hub) {
  if (opening === null) return;
  const card = hub.cards.find(
    (card) => `${card.game}:${card.name}`.toLowerCase() === opening && !card.closed,
  );
  opening = null;
  if (card) send({ t: "attach", id: card.id });
}

function showHub() {
  play = null;
  $("play").hidden = true;
  $("desktop").hidden = true;
  document.body.classList.remove("wide-play");
  $("hub").hidden = false;
  closeMenu();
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
    el.append(top, gauges(card.vitals), room, actions);
    cards.append(el);
  }
  $("no-cards").hidden = hub.cards.length > 0;
  const offered = $("offered");
  offered.replaceChildren();
  for (const name of hub.offered) {
    offered.append(button(`Launch ${name}`, () => send({ t: "launch", name })));
  }
  $("no-offered").hidden = hub.offered.length > 0;
  // Teams are made in the desktop's hub; here each starts with a tap, its
  // characters said beside it.
  const teams = $("teams");
  teams.replaceChildren();
  for (const team of hub.teams) {
    const el = document.createElement("div");
    el.className = "team";
    const members = document.createElement("span");
    members.className = "small muted";
    members.textContent = team.members.join(", ");
    el.append(button(`Launch ${team.name}`, () => send({ t: "launch_team", name: team.name })), members);
    teams.append(el);
  }
  $("teams-part").hidden = hub.teams.length === 0;
  drawListing(hub.listing);
  if (hub.said) say(hub.said);
}

/** The characters the account typed in the login form has, each logged in
 * with a tap. */
function drawListing(listing) {
  const characters = $("login-characters");
  characters.replaceChildren();
  if (!listing || !loginTyped || listing.account.toLowerCase() !== loginTyped.account.toLowerCase()) return;
  for (const character of listing.characters) {
    characters.append(
      button(`Log in ${character}`, () => send({ t: "login", ...loginTyped, character })),
    );
  }
}

$("login-form").addEventListener("submit", (event) => {
  event.preventDefault();
  loginTyped = {
    account: $("login-account").value.trim(),
    password: $("login-password").value,
    game: $("login-game").value,
    remember: $("login-remember").checked,
  };
  send({ t: "characters", ...loginTyped });
});

// ---- The wide layout's saving, over the socket. ----

/** Requests asked of Hydra and not yet answered, by number. */
const asked = new Map();
let asks = 0;

/**
 * A `fetch` for the wide layout's store: its requests asked over the socket,
 * each naming the character it is for.
 */
function socketFetch(_endpoint, { method, body, character } = {}) {
  return new Promise((resolve, reject) => {
    const ask = ++asks;
    if (!send({ t: "layout", ask, method, body: body ?? null, character: character ?? null })) {
      reject(new Error("Hydra is not answering"));
      return;
    }
    asked.set(ask, {
      resolve: (answer) =>
        resolve({
          status: answer.status,
          ok: answer.status >= 200 && answer.status < 300,
          shared: answer.shared,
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
  // A private window: the wide layout is kept with Hydra alone.
}

const wideLayout = new WideLayout($("desktop"), {
  storage: createLayoutStore({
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
      $("wide").classList.toggle(`shows-${id}`, shown.has(id));
    }
  },
});

const desktopStory = new LineLog($("story-output"), tapped, (bottom) => {
  $("story-bottom").hidden = bottom;
});
const phone = new Phone([], {
  tapped,
  go,
  press,
  renderGroup: (el, name) => buttons.renderGroup(el, name),
  effects: (title, lists) => {
    const el = document.createElement("div");
    el.className = "effect-list";
    renderEffects(el, play?.view, lists, "None");
    openForm(title, el);
  },
  // A chip's own rows: what it gathered, the ones up first, a named
  // effect not up listed down.
  chip: (chip) => {
    const el = document.createElement("div");
    el.className = "effect-list";
    for (const row of chip.rows) {
      const entry = document.createElement("div");
      entry.className = "effect-entry";
      if (!row.up) entry.classList.add("muted");
      const name = document.createElement("span");
      name.textContent = row.name;
      const left = document.createElement("time");
      left.textContent = row.up ? (row.left == null ? "" : clockOf(row.left)) : "down";
      entry.append(name, left);
      el.append(entry);
    }
    openForm(chip.name, el);
  },
});
// The wheel shown: this Hydra's, when it has one and the layout says it
// comes first; else the phone's own. A slice of the phone's sends what the
// page keeps for it; one of Hydra's is read from the character's files.
let hostWheel = null;
const touchWheel = new TouchWheel($("puck"), $("wheel-layer"), (wheel, path) => {
  if (wheel === wheelEditor.wheel.name && touchWheel.wheel?.own) {
    const command = wheelEditor.command(path);
    if (command?.trim()) send({ t: "button", command });
  } else {
    send({ t: "wheel", wheel, path });
  }
});
function showWheel() {
  const { wheel } = ui();
  touchWheel.set(wheel.host_first && hostWheel ? hostWheel : (wheelEditor.shown() ?? hostWheel));
}
const streamLogs = new Map(
  STREAMS.map((id) => [id, new LineLog($(`${id}-output`), tapped)]),
);

function register(id, slices, render) {
  wideLayout.register({ id, slices, render: (_state, context) => render(context.body) });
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
register("known-spells", ["view"], (body) => renderSpells(body, play.view, tapped));
register("eg-merchants", ["view"], (body) => renderMerchants(body, play.view, tapped));
register("injuries", ["view"], (body) => renderInjuries(body, play.view, play.doll));
register("hotbars", ["hotbars"], (body) => renderHotbars(body, play.hotbars, press));

// ---- One character. ----

const wideScreen = window.matchMedia("(min-width: 900px)");
const mediumScreen = window.matchMedia("(min-width: 600px)");

/** The shape this device chose, or `auto`. */
function chosenShape() {
  // The wide shape was once kept by another name.
  const kept = stored(SHAPE_KEY);
  const chosen = kept === "workspace" ? "wide" : kept;
  return SHAPES.some(([id]) => id === chosen) ? chosen : "auto";
}

/**
 * The shape a character is shown in now. A shape chosen needs room for
 * it: below 600 pixels wide every shape is the phone's.
 */
function shape() {
  const chosen = chosenShape();
  if (!mediumScreen.matches) return "phone";
  if (chosen !== "auto") return chosen;
  return wideScreen.matches ? "wide" : "medium";
}

function wide() {
  return shape() === "wide";
}


/**
 * The streams as the setting says: a chip for each with one, in order,
 * and the lines of those not in the story kept out of it; Hydra is asked
 * for the lines of the chips' and the wide layout's.
 */
function restream() {
  const placed = streams(known);
  const chips = placed.filter((stream) => stream.chip).map(({ id, name }) => ({ id, name }));
  phone.chips(chips);
  const out = placed.filter((stream) => !stream.story).map(({ id }) => id);
  $("stream-style").textContent = out
    .map((id) => `#play #story [data-stream="${CSS.escape(id)}"] { display: none; }`)
    .join("\n");
  // What the story shows changed: its prompts folded again to match.
  phone.story.foldPrompts();
  desktopStory.foldPrompts();
  if (!play) return;
  for (const { id } of chips) {
    if (!play.streams.has(id)) play.streams.set(id, new Lines(play.streamLines));
  }
  for (const id of STREAMS) {
    if (!play.streams.has(id)) play.streams.set(id, new Lines(play.streamLines));
  }
  send({ t: "streams", ids: [...new Set([...chips.map(({ id }) => id), ...STREAMS])] });
}

/** What this computer keeps of the phone's own, by kind, once asked. */
let synced = null;
/** The kind being copied from this computer, taken up when its text comes. */
let copying = null;

/** `text`, this computer's copy of `kind`, made the phone's and worn. */
function takeFromComputer(kind, text) {
  let value;
  try {
    value = JSON.parse(text);
  } catch {
    say(`The ${kind} from this computer do not read.`);
    return;
  }
  switch (kind) {
    case "buttons":
      buttons.keep(value);
      break;
    case "wheel":
      wheelEditor.replace(value);
      showWheel();
      break;
    case "ui":
      write("ui", value);
      wearUi();
      drawButtons();
      restream();
      drawRail();
      showWheel();
      break;
    default:
      return;
  }
  say(`The ${kind} are this phone's now.`);
}

/** Copy `kind` `to` this computer, or `from` it. */
function sync(kind, direction) {
  if (kind === "highlights") {
    if (direction === "to") {
      const copy = read("highlights");
      if (typeof copy?.text !== "string") {
        say("This phone has no copy of the triggers yet: copy from a computer first.");
        return;
      }
      send({ t: "highlights_merge", text: copy.text });
    } else {
      copying = "highlights";
      send({ t: "highlights_text" });
    }
    return;
  }
  if (direction === "to") {
    const value = read(kind);
    if (value === null) {
      say(`This phone has no ${kind} to copy.`);
      return;
    }
    send({ t: "phone_put", kind, text: JSON.stringify(value) });
    return;
  }
  copying = kind;
  send({ t: "phone_get", kind });
}

function attached(message) {
  play = newPlay(message);
  synced = synced ?? {};
  for (const kind of ["buttons", "wheel", "ui"]) send({ t: "phone_get", kind });
  send({ t: "highlights_text" });
  wanted = message.id;
  store(SHOWN_KEY, String(message.id));
  known = Array.isArray(message.streams) ? message.streams : [];
  restream();
  $("name").textContent = message.name;
  $("desktop-name").textContent = `${message.name} · ${message.game}`;
  // The same character again (the connection came back): its layout is
  // synchronized with Hydra again, a save that failed meanwhile sent.
  if (!wideLayout.setCharacter(`${message.game}:${message.name}`)) wideLayout.resync();
  inventory.reopened();
  tasks.reopened();
  trainer.reopened();
  notes.reopened();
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
    wideLayout.render(play, null);
    drawView();
  } else {
    phone.show(play, shape() === "medium");
  }
}

wideScreen.addEventListener("change", showShape);
mediumScreen.addEventListener("change", showShape);

function drawView() {
  const view = play?.view;
  if (!view) return;
  if (wide()) {
    $("desktop-state").textContent = view.state;
    $("desktop-state").dataset.state = view.state === "Connected" ? "connected" : "";
    wideLayout.render(play, ["view"]);
    return;
  }
  phone.view();
}

// ---- The object menu. ----

function openMenu(noun, groups) {
  $("sheet-title").textContent = noun;
  const entries = $("sheet-entries");
  entries.replaceChildren();
  // Each category folds, closed until opened, within the one it is under:
  // `roleplay › swear` inside `roleplay`.
  const folds = new Map();
  const fold = (under) => {
    let holder = entries;
    for (let depth = 1; depth <= under.length; depth++) {
      const key = under.slice(0, depth).join("\u0000");
      let details = folds.get(key);
      if (!details) {
        details = document.createElement("details");
        const summary = document.createElement("summary");
        summary.textContent = under[depth - 1];
        details.append(summary);
        holder.append(details);
        folds.set(key, details);
      }
      holder = details;
    }
    return holder;
  };
  let firstGroup = true;
  for (const group of groups) {
    const holder = fold(group.under);
    if (!group.under.length && !firstGroup) {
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

/** A sheet titled `title` holding `el`: a form. */
function openForm(title, el) {
  $("sheet-title").textContent = title;
  $("sheet-entries").replaceChildren(el);
  $("sheet").hidden = false;
}

/** A sheet titled `title` of `entries`, each `{ label, run, disabled }`. */
function openSheet(title, entries) {
  $("sheet-title").textContent = title;
  const holder = $("sheet-entries");
  holder.replaceChildren();
  for (const entry of entries) {
    const el = button(entry.label, () => {
      closeMenu();
      entry.run();
    });
    el.className = "entry";
    el.disabled = entry.disabled === true;
    holder.append(el);
  }
  $("sheet").hidden = false;
}

// ---- What the player does. ----

/** What was typed, kept in this browser across visits, oldest first. */
const HISTORY_KEY = "hydra.history";
const HISTORY_MOST = 100;
const typed = (() => {
  try {
    const kept = JSON.parse(stored(HISTORY_KEY) || "[]");
    return Array.isArray(kept) ? kept.filter((line) => typeof line === "string") : [];
  } catch {
    return [];
  }
})();
let typedAt = typed.length;

/** Send what `input` holds, kept for Up and Down and the ghost. */
function sendTyped(input, log) {
  const line = input.value;
  if (!line.trim()) return;
  send({ t: "send", line });
  if (typed[typed.length - 1] !== line) typed.push(line);
  if (typed.length > HISTORY_MOST) typed.shift();
  store(HISTORY_KEY, JSON.stringify(typed));
  typedAt = typed.length;
  input.value = "";
  ghost();
  log.toBottom();
}

/** Up and Down in `input` walk what was typed. */
function walkTyped(input) {
  input.addEventListener("keydown", (event) => {
    if (event.key !== "ArrowUp" && event.key !== "ArrowDown") return;
    event.preventDefault();
    typedAt = Math.max(0, Math.min(typed.length, typedAt + (event.key === "ArrowUp" ? -1 : 1)));
    input.value = typed[typedAt] ?? "";
    ghost();
  });
}

/** The newest line typed before that begins as `start` does, longer than it. */
function suggested(start) {
  if (!start) return null;
  for (let at = typed.length - 1; at >= 0; at -= 1) {
    if (typed[at].length > start.length && typed[at].startsWith(start)) return typed[at];
  }
  return null;
}

/** The ghost behind the phone's input: the rest of the line suggested. */
function ghost() {
  const line = $("line").value;
  const whole = suggested(line);
  $("ghost").textContent = whole ? line + whole.slice(line.length) : "";
}

$("line").addEventListener("input", ghost);
$("line").addEventListener("keydown", (event) => {
  if (event.key !== "Tab" && event.key !== "ArrowRight") return;
  const whole = suggested($("line").value);
  if (!whole || (event.key === "ArrowRight" && $("line").selectionStart !== $("line").value.length)) return;
  event.preventDefault();
  $("line").value = whole;
  ghost();
});

// ↻: the last line again; held, the lines before to pick from.
$("alerts").addEventListener("click", () => {
  for (const banner of alertsShown.banners) alertsGone.add(banner.key);
  drawAlerts();
});
$("repeat").addEventListener("click", () => {
  const last = typed[typed.length - 1];
  if (last && !repeatHeld) send({ t: "send", line: last });
  repeatHeld = false;
});
let repeatHeld = false;

$("input").addEventListener("submit", (event) => {
  event.preventDefault();
  sendTyped($("line"), phone.log());
});
$("command-form").addEventListener("submit", (event) => {
  event.preventDefault();
  sendTyped($("command-input"), desktopStory);
});
walkTyped($("line"));
walkTyped($("command-input"));

function backToHub() {
  if (inventory.isOpen) inventory.close();
  if (tasks.isOpen) tasks.close();
  if (trainer.isOpen) trainer.close();
  if (notes.isOpen) notes.close();
  wanted = null;
  store(SHOWN_KEY, null);
  showHub();
  send({ t: "hub" });
}

$("back").addEventListener("click", backToHub);
// ---- The phone's own buttons: in group panels, and on the rail. ----

const buttons = new Buttons({
  send: (command) => send({ t: "button", command }),
  type: (text) => {
    const line = $("line");
    line.value = line.value.trim() ? `${line.value} ${text}` : text;
  },
  line: () => $("line").value,
  clear: () => {
    $("line").value = "";
  },
  app: (action) => {
    switch (action) {
      case "drawer_left":
      case "drawer_right":
        phone.open(action.slice("drawer_".length));
        break;
      case "inventory":
        inventory.open();
        break;
      case "tasks":
        tasks.open();
        break;
      case "trainer":
        trainer.open();
        break;
      case "notes":
        notes.open();
        break;
      case "settings":
        settings.open();
        break;
      case "wheel_editor":
        wheelEditor.open();
        break;
      case "hub":
        backToHub();
        break;
      default:
    }
  },
  sheet: openSheet,
  form: openForm,
  close: closeMenu,
  changed: () => drawButtons(),
});

/** The rail above the input: the group the layout says, if shown. */
function drawRail() {
  const { rail } = ui();
  const groups = buttons.groups();
  $("rail").hidden = !rail.shown;
  if (!rail.shown) return;
  const name = groups.includes(rail.group) ? rail.group : groups[0];
  buttons.renderRail($("rail"), name, () => {
    openSheet(
      "Which group",
      groups.map((group) => ({
        label: group,
        run: () => {
          keepUi({ rail: { ...rail, group } });
          drawRail();
        },
      })),
    );
  });
}

/** The group panels, the rail and the floating buttons, from the buttons as they are. */
function drawButtons() {
  phone.groups(buttons.groups());
  phone.arrange(panels(buttons.groups()));
  drawRail();
  buttons.renderFloating($("floating-layer"), $("story-wrap"));
}

buttons.hold($("repeat"), () => {
  repeatHeld = true;
  openSheet(
    "Send again",
    typed
      .slice(-15)
      .reverse()
      .map((line) => ({ label: line, run: () => send({ t: "send", line }) })),
  );
});

// Keep the screen on, in a browser that can: the app keeps it on itself.
const WAKE_KEY = "hydra.wake";
let wakeLock = null;
async function wake(wanted) {
  if (wanted && !wakeLock && document.visibilityState === "visible") {
    try {
      wakeLock = await navigator.wakeLock.request("screen");
      wakeLock.addEventListener("release", () => {
        wakeLock = null;
      });
    } catch {
      wakeLock = null;
    }
  } else if (!wanted && wakeLock) {
    await wakeLock.release();
    wakeLock = null;
  }
  $("wake").setAttribute("aria-pressed", String(wanted));
  $("wake").textContent = wanted ? "☾" : "☽";
}
if (navigator.wakeLock && !inApp) {
  $("wake").hidden = false;
  $("wake").addEventListener("click", () => {
    const wanted = $("wake").getAttribute("aria-pressed") !== "true";
    store(WAKE_KEY, wanted ? "1" : null);
    wake(wanted);
  });
  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "visible" && stored(WAKE_KEY) === "1") wake(true);
  });
  if (stored(WAKE_KEY) === "1") wake(true);
}

const wheelEditor = new WheelEditor({
  form: openForm,
  close: closeMenu,
  changed: showWheel,
});
const settings = new Settings(SHAPES, {
  roomy: () => mediumScreen.matches,
  reshape: showShape,
  wear: (name) => send({ t: "theme", name }),
  arrange: (placed) => phone.arrange(placed),
  groups: () => buttons.groups(),
  addButton: () => buttons.edit(null),
  rail: drawRail,
  known: () => known,
  restream,
  synced: () => synced,
  sync,
  wheel: showWheel,
  editWheel: () => wheelEditor.open(),
});
showWheel();
$("set-kept").textContent =
  where() === "app"
    ? "Shape, text size and theme are this device's. Panels and buttons are kept by the app, for every Hydra it opens."
    : "Shape, text size and theme are this device's. Panels and buttons are kept by this browser, for this site.";
const highlighter = new HighlightEditor(send);
$("set-highlights").addEventListener("click", () => highlighter.open());
offerSelection($("hl-from"), highlighter);
const inventory = new InventoryPanel(send, tapped);
$("drawer-inventory").addEventListener("click", () => inventory.open());
$("desktop-inventory").addEventListener("click", () => inventory.open());
const tasks = new TasksPanel(send, tapped);
$("drawer-tasks").addEventListener("click", () => tasks.open());
$("desktop-tasks").addEventListener("click", () => tasks.open());
const trainer = new TrainerPanel(send);
$("drawer-trainer").addEventListener("click", () => trainer.open());
$("desktop-trainer").addEventListener("click", () => trainer.open());
const notes = new NotesPanel(send, tapped);
$("drawer-notes").addEventListener("click", () => notes.open());
$("desktop-notes").addEventListener("click", () => notes.open());
$("view-open").addEventListener("click", () => settings.open());
$("desktop-view").addEventListener("click", () => settings.open());
wearTextSize();
wearUi();
drawButtons();
$("desktop-back").addEventListener("click", backToHub);

$("bottom").addEventListener("click", () => phone.log().toBottom());
$("hydras").hidden = !inApp;
$("hydras").href = HYDRAS;
$("story-bottom").addEventListener("click", () => desktopStory.toBottom());

$("sheet").addEventListener("click", (event) => {
  if (event.target === $("sheet")) closeMenu();
});
$("sheet-close").addEventListener("click", closeMenu);

window.addEventListener("pagehide", () => wideLayout.flush());

// iOS does not shrink the page for the keyboard: it slides what is shown
// over the page instead. The page follows what is shown (`--vvh`, and the
// slide undone while there is one), so the command line stays above the
// keyboard and the header on screen, and a story at its newest line stays
// there.
const viewport = window.visualViewport;
function followViewport() {
  if (!viewport) return;
  document.documentElement.style.setProperty("--vvh", `${viewport.height}px`);
  const slid = viewport.pageTop > 0 ? `translateY(${viewport.pageTop}px)` : "";
  $("play").style.transform = slid;
  $("desktop").style.transform = slid;
  phone.log().resized();
  desktopStory.resized();
  // A field the keyboard came up for stays in sight in the hub's own scroll.
  const typing = document.activeElement;
  if (typing && $("hub").contains(typing) && typing.matches("input, select")) {
    typing.scrollIntoView({ block: "nearest" });
  }
}
if (viewport) {
  viewport.addEventListener("resize", followViewport);
  viewport.addEventListener("scroll", followViewport);
  // A slide of the whole document (an iPad's) moves without the viewport
  // saying so.
  window.addEventListener("scroll", followViewport);
  followViewport();
}

connect();
