// Hydra's web page: the hub, and one character at a time.
//
// The page draws what Hydra sends and sends back what was typed or tapped;
// it decides nothing about the game. Game text is always set as text, never
// as markup. The pairing comes once in the address (#pairing=...), is kept
// in this browser, and is said first on every connection.

const PAIRING_KEY = "hydra.pairing";
const SHOWN_KEY = "hydra.shown";
const MAX_LINES = 1000;
const SAID_FOR_MS = 8000;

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
let pairing = stored(PAIRING_KEY);
{
  const match = location.hash.match(/pairing=([0-9a-f]+)/i);
  if (match) {
    pairing = match[1];
    store(PAIRING_KEY, pairing);
    history.replaceState(null, "", location.pathname);
  }
}

let socket = null;
let retry = 0;
let refused = false;
// The character shown, by its session's number; null on the hub.
let shown = null;
const wantedAtStart = stored(SHOWN_KEY);
let wanted = wantedAtStart === null ? null : Number(wantedAtStart);

function send(message) {
  if (socket && socket.readyState === WebSocket.OPEN) {
    socket.send(JSON.stringify(message));
  }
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
      addLines(message.from, message.lines);
      break;
    case "view":
      drawView(message);
      break;
    case "menu":
      openMenu(message.noun, message.groups);
      break;
    case "said":
      say(message.text);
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
  clearTimeout(saidTimer);
  saidTimer = setTimeout(() => {
    $("hub-said").hidden = true;
    $("play-said").hidden = true;
  }, SAID_FOR_MS);
}

// ---- Runs: styled text, links tapped. ----

function runEl(run) {
  const el = document.createElement("span");
  el.textContent = run.text;
  if (run.color) el.style.color = run.color;
  else if (run.token) el.style.color = `var(--t-${run.token})`;
  if (run.background) el.style.background = run.background;
  if (run.bold) el.style.fontWeight = "600";
  if (run.mono) el.className = "mono";
  if (run.link) {
    el.classList.add("link");
    el.addEventListener("click", (event) => {
      event.stopPropagation();
      tapped(run.link);
    });
  }
  return el;
}

function runsEl(runs, tag = "span") {
  const el = document.createElement(tag);
  for (const run of runs) el.append(runEl(run));
  return el;
}

function tapped(link) {
  if (link.kind === "url") {
    window.open(link.href, "_blank", "noopener");
    return;
  }
  send({ t: "link", link });
}

// ---- The hub. ----

function showHub() {
  shown = null;
  $("play").hidden = true;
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
      const play = button("Play", () => send({ t: "attach", id: card.id }));
      play.classList.add("play");
      actions.append(play);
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

function button(text, onClick) {
  const el = document.createElement("button");
  el.type = "button";
  el.textContent = text;
  el.addEventListener("click", onClick);
  return el;
}

// ---- One character. ----

// The story's lines on the page, oldest first, and the first one's number.
let lines = [];
let first = null;

function attached(message) {
  shown = message.id;
  wanted = message.id;
  store(SHOWN_KEY, String(message.id));
  $("name").textContent = message.name;
  $("story").replaceChildren();
  lines = [];
  first = null;
  $("hub").hidden = true;
  $("play").hidden = false;
}

function atBottom(el) {
  return el.scrollHeight - el.scrollTop - el.clientHeight < 40;
}

function lineEl(line) {
  const el = runsEl(line.runs, "div");
  el.className = `line ${line.kind}`;
  return el;
}

function addLines(from, incoming) {
  const story = $("story");
  const follow = atBottom(story);
  if (first === null || from < first) {
    story.replaceChildren();
    lines = [];
    first = from;
  }
  const have = first + lines.length;
  if (from > have) {
    const gap = lineEl({ kind: "gap", runs: [{ text: "— lines were lost here —", token: "warning" }] });
    story.append(gap);
  }
  // Lines from `from` on are replaced: the last one sent may have changed.
  const keep = Math.max(0, Math.min(lines.length, from - first));
  for (const el of lines.splice(keep)) el.remove();
  if (from > have) first = from - lines.length;
  for (const line of incoming) {
    const el = lineEl(line);
    story.append(el);
    lines.push(el);
  }
  while (lines.length > MAX_LINES) {
    lines.shift().remove();
    first += 1;
  }
  if (follow) story.scrollTop = story.scrollHeight;
  $("bottom").hidden = atBottom(story);
}

function drawView(view) {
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
    if (held) hand.append(runsEl(held));
    else hand.append("?");
    hands.append(hand);
  }
  drawRoom(view.room);
}

function drawRoom(room) {
  const el = $("room");
  el.replaceChildren();
  if (room.title) {
    const title = document.createElement("div");
    title.className = "title";
    title.textContent = room.title;
    el.append(title);
  }
  if (room.description.length) el.append(runsEl(room.description, "p"));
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
      p.append(runEl(item));
    });
    el.append(p);
  }
  if (room.exits) {
    const exits = document.createElement("div");
    exits.className = "exits";
    for (const exit of room.exits) {
      exits.append(button(exit, () => send({ t: "send", line: exit })));
    }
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

$("input").addEventListener("submit", (event) => {
  event.preventDefault();
  const input = $("line");
  const line = input.value;
  if (!line.trim()) return;
  send({ t: "send", line });
  if (typed[typed.length - 1] !== line) typed.push(line);
  if (typed.length > 100) typed.shift();
  typedAt = typed.length;
  input.value = "";
  const story = $("story");
  story.scrollTop = story.scrollHeight;
});

$("line").addEventListener("keydown", (event) => {
  if (event.key !== "ArrowUp" && event.key !== "ArrowDown") return;
  event.preventDefault();
  typedAt = Math.max(0, Math.min(typed.length, typedAt + (event.key === "ArrowUp" ? -1 : 1)));
  $("line").value = typed[typedAt] ?? "";
});

$("back").addEventListener("click", () => {
  wanted = null;
  store(SHOWN_KEY, null);
  showHub();
  send({ t: "hub" });
});

$("room-toggle").addEventListener("click", () => {
  const room = $("room");
  room.hidden = !room.hidden;
  $("room-toggle").setAttribute("aria-expanded", String(!room.hidden));
});

$("story").addEventListener("scroll", () => {
  $("bottom").hidden = atBottom($("story"));
});

$("bottom").addEventListener("click", () => {
  const story = $("story");
  story.scrollTop = story.scrollHeight;
});

$("sheet").addEventListener("click", (event) => {
  if (event.target === $("sheet")) closeMenu();
});
$("sheet-close").addEventListener("click", closeMenu);

connect();
