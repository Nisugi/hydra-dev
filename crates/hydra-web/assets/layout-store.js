import { layoutStorageKey } from "./layout.js";

const DEFAULT_ENDPOINT = "/layout";
const STORAGE_ENVELOPE_VERSION = 1;
const KEEPALIVE_MAX_BYTES = 48 * 1024;

/**
 * Persist the wide layout in this browser and with Hydra.
 *
 * Each character has one origin-local, revisioned envelope. It is written
 * before any request to Hydra and remains marked unconfirmed until Hydra has
 * accepted that exact revision. Hydra's file, in its data folder, is shared by
 * every browser and device. Requests are made as HTTP's would be, through
 * `fetchImpl`: the page hands one that asks over its socket. Each names the
 * character it is for (`init.character`), so a save still waiting when the
 * page shows another character is kept as the first's.
 *
 * A character uses the layout every character shares, unless it has one of
 * its own: each answer from Hydra says which (`isShared`), and `change`
 * shares the character's own, takes a copy of the shared one, or goes back
 * to it.
 *
 * A browser that will not keep it -- no storage, storage full, a private
 * window -- does not stop the save: the envelope is held in this page's
 * memory instead, read before the browser's, and still sent to Hydra. Only
 * with nowhere to keep it at all, neither the browser nor Hydra, is a save
 * refused.
 */
export function createLayoutStore({
  localStorage = null,
  fetchImpl = globalThis.fetch?.bind(globalThis),
  token = () => "",
  endpoint = DEFAULT_ENDPOINT,
  now = () => Date.now(),
} = {}) {
  const saveChains = new Map();
  // Whether each character uses the shared layout, as Hydra last said.
  const sharing = new Map();

  /** What `response` says of `character`'s sharing, noted. */
  function noteSharing(character, response) {
    if (typeof response?.shared === "boolean") sharing.set(character, response.shared);
  }
  // Envelopes the browser would not keep, by key: read before its storage.
  const held = new Map();

  function localRead(key) {
    if (held.has(key)) return held.get(key);
    if (!localStorage || typeof localStorage.getItem !== "function") return null;
    try {
      const value = localStorage.getItem(key);
      return typeof value === "string" && value ? value : null;
    } catch {
      return null;
    }
  }

  function localWrite(key, value) {
    if (!localStorage || typeof localStorage.setItem !== "function") return false;
    try {
      localStorage.setItem(key, String(value));
      return true;
    } catch {
      return false;
    }
  }

  function encodeEnvelope(layout, revision, confirmed = false) {
    let parsed;
    try {
      parsed = JSON.parse(String(layout));
    } catch (error) {
      throw new Error("layout is not valid JSON", { cause: error });
    }
    const remote = {
      storage_version: STORAGE_ENVELOPE_VERSION,
      revision,
      layout: parsed,
    };
    return Object.freeze({
      storage_version: STORAGE_ENVELOPE_VERSION,
      revision,
      confirmed,
      layout: String(layout),
      body: JSON.stringify(remote),
      localBody: JSON.stringify({ ...remote, confirmed }),
    });
  }

  function decodeEnvelope(raw, confirmedByDefault = false) {
    if (typeof raw !== "string" || !raw) return null;
    try {
      const parsed = JSON.parse(raw);
      if (
        parsed?.storage_version !== STORAGE_ENVELOPE_VERSION ||
        !Number.isSafeInteger(parsed.revision) ||
        parsed.revision < 0 ||
        !parsed.layout ||
        typeof parsed.layout !== "object" ||
        Array.isArray(parsed.layout)
      ) {
        return null;
      }
      return encodeEnvelope(
        JSON.stringify(parsed.layout),
        parsed.revision,
        typeof parsed.confirmed === "boolean" ? parsed.confirmed : confirmedByDefault,
      );
    } catch {
      return null;
    }
  }

  function storedRecord(character) {
    return decodeEnvelope(localRead(layoutStorageKey(character)));
  }

  function read(character) {
    const raw = localRead(layoutStorageKey(character));
    return decodeEnvelope(raw)?.layout || raw;
  }

  function nextRevision(character) {
    const current = Number(now());
    const timestamp = Number.isSafeInteger(current) && current > 0 ? current : Date.now();
    return Math.max(timestamp, (storedRecord(character)?.revision || 0) + 1);
  }

  /** Kept in the browser, or held in memory when it will not: whether the
   * browser kept it. */
  function storeRecord(character, record) {
    const key = layoutStorageKey(character);
    held.delete(key);
    if (localWrite(key, record.localBody)) return true;
    held.set(key, record.localBody);
    return false;
  }

  function authorization() {
    const value = typeof token === "function" ? token() : token;
    return typeof value === "string" && value ? `Bearer ${value}` : null;
  }

  function utf8Length(text) {
    if (typeof TextEncoder === "function") return new TextEncoder().encode(text).byteLength;
    return text.length;
  }

  async function putRemote(character, record, authorizationHeader) {
    const response = await fetchImpl(endpoint, {
      character,
      method: "PUT",
      cache: "no-store",
      keepalive: utf8Length(record.body) <= KEEPALIVE_MAX_BYTES,
      headers: {
        Authorization: authorizationHeader,
        "Content-Type": "application/json",
      },
      body: record.body,
    });
    noteSharing(character, response);
    if (response.status === 412) {
      const current = decodeEnvelope(await response.text(), true);
      if (!current) throw new Error("layout conflict response was invalid");
      return Object.freeze({ status: "superseded", current });
    }
    if (!response.ok) throw new Error(`layout save failed (${response.status})`);
    return Object.freeze({ status: "saved" });
  }

  function reconcile(character, record, result) {
    const local = storedRecord(character);
    if (result.status === "saved") {
      if (!local || local.revision <= record.revision) {
        const confirmed = encodeEnvelope(record.layout, record.revision, true);
        storeRecord(character, confirmed);
        return Object.freeze({ saved: true, revision: record.revision, layout: record.layout });
      }
      return Object.freeze({
        saved: true,
        revision: record.revision,
        layout: local.layout,
      });
    }

    const winner = result.current;
    if (local && local.revision > winner.revision) {
      return Object.freeze({
        superseded: true,
        revision: local.revision,
        layout: local.layout,
      });
    }
    storeRecord(character, winner);
    return Object.freeze({
      superseded: true,
      revision: winner.revision,
      layout: winner.layout,
    });
  }

  async function load(character) {
    if (typeof fetchImpl !== "function") return null;
    const authorizationHeader = authorization();
    if (!authorizationHeader) return null;
    const key = layoutStorageKey(character);
    const startingRaw = localRead(key);
    const local = decodeEnvelope(startingRaw);
    if (local && !local.confirmed && local.revision > 0) {
      const result = reconcile(character, local, await putRemote(character, local, authorizationHeader));
      return result.layout;
    }

    const response = await fetchImpl(endpoint, {
      character,
      method: "GET",
      cache: "no-store",
      headers: { Authorization: authorizationHeader },
    });
    noteSharing(character, response);
    const currentRaw = localRead(key);
    const current = decodeEnvelope(currentRaw);
    if (response.status === 404 || response.status === 409) {
      return currentRaw !== startingRaw ? (current?.layout || currentRaw) : null;
    }
    if (!response.ok) throw new Error(`layout load failed (${response.status})`);
    const value = await response.text();
    if (!value) return currentRaw !== startingRaw ? (current?.layout || currentRaw) : null;
    const shared = decodeEnvelope(value, true);
    if (!shared) {
      // Compatibility with an unversioned server response.
      if (currentRaw !== startingRaw && current) return current.layout;
      localWrite(key, value);
      return value;
    }
    if (current && (current.revision > shared.revision || !current.confirmed)) {
      return current.layout;
    }
    storeRecord(character, shared);
    return shared.layout;
  }

  function write(character, value) {
    const record = encodeEnvelope(String(value), nextRevision(character));
    const kept = storeRecord(character, record);
    const authorizationHeader = typeof fetchImpl === "function" ? authorization() : null;
    if (!authorizationHeader) {
      // Neither the browser nor Hydra keeps it: said, not lost quietly.
      return kept
        ? Promise.resolve()
        : Promise.reject(new Error("layout could not be persisted"));
    }

    const key = layoutStorageKey(character);
    const previous = saveChains.get(key) || Promise.resolve();
    const current = previous
      .catch(() => {})
      .then(async () => reconcile(
        character,
        record,
        await putRemote(character, record, authorizationHeader),
      ));
    saveChains.set(key, current);
    const release = () => {
      if (saveChains.get(key) === current) saveChains.delete(key);
    };
    current.then(release, release);
    return current;
  }

  function flush(character) {
    if (typeof fetchImpl !== "function") return Promise.resolve(null);
    const authorizationHeader = authorization();
    if (!authorizationHeader) return Promise.resolve(null);
    const record = storedRecord(character);
    if (!record || record.confirmed || record.revision === 0) return Promise.resolve(null);
    // putRemote calls fetchImpl before its first suspension, handing the sole
    // durable, unconfirmed envelope to the browser's keepalive queue now.
    return putRemote(character, record, authorizationHeader)
      .then((result) => reconcile(character, record, result));
  }

  /** Whether `character` uses the layout every character shares. */
  function isShared(character) {
    return sharing.get(character) ?? true;
  }

  /**
   * `SHARE` the character's own, take an `OWN` copy of the shared one, or go
   * back to the `SHARED` one: the layout it uses then, kept as its own here.
   */
  async function change(character, method) {
    if (typeof fetchImpl !== "function") throw new Error("Hydra is not answering");
    const authorizationHeader = authorization();
    if (!authorizationHeader) throw new Error("Hydra is not answering");
    const response = await fetchImpl(endpoint, {
      character,
      method,
      cache: "no-store",
      headers: { Authorization: authorizationHeader },
    });
    noteSharing(character, response);
    if (!response.ok) throw new Error(`layout change failed (${response.status})`);
    const kept = decodeEnvelope(await response.text(), true);
    if (kept) storeRecord(character, kept);
    return kept?.layout ?? null;
  }

  return Object.freeze({ read, load, write, flush, isShared, change });
}
