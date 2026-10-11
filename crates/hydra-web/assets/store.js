// What the phone keeps as its own, whichever Hydra the page is on: its
// buttons, its wheel, and how its page is laid out (`ui`). In the HydraFE
// app the files are the app's: it hands them to the page as it loads
// (`window.hydraPhone`) and writes each as the page saves it, so the same
// buttons serve attached to the computer and on the phone's own Hydra. In a
// browser the page keeps them itself, for this site alone.

const PREFIX = "hydra.phone.";

/** The app's way to write, when the page is in the app. */
function bridge() {
  return window.webkit?.messageHandlers?.hydra ?? null;
}

/** Where what the phone keeps is: `app`, or `browser`. */
export function where() {
  return bridge() ? "app" : "browser";
}

/** What is kept as `kind`, parsed; `null` with nothing, or nothing that reads. */
export function read(kind) {
  let text = null;
  if (bridge()) {
    text = window.hydraPhone?.[kind] ?? null;
  } else {
    try {
      text = localStorage.getItem(PREFIX + kind);
    } catch {
      text = null;
    }
  }
  if (typeof text !== "string") return null;
  try {
    return JSON.parse(text);
  } catch {
    return null;
  }
}

/** When `kind` was last written on this device, seconds since the epoch; 0 for never. */
export function changedAt(kind) {
  try {
    return Number(localStorage.getItem(`${PREFIX}${kind}.at`)) || 0;
  } catch {
    return 0;
  }
}

/** Keep `value` as `kind`. */
export function write(kind, value) {
  const text = JSON.stringify(value);
  try {
    localStorage.setItem(`${PREFIX}${kind}.at`, String(Math.floor(Date.now() / 1000)));
  } catch {
    // Not known when, then.
  }
  const app = bridge();
  if (app) {
    // The page's own copy for this visit: a read before the app has
    // written sees what was saved.
    window.hydraPhone = { ...(window.hydraPhone ?? {}), [kind]: text };
    app.postMessage({ kind, text });
    return;
  }
  try {
    localStorage.setItem(PREFIX + kind, text);
  } catch {
    // A private window keeps nothing: what was saved holds for this visit.
  }
}
