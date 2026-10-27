import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";

// The store, with the layout module it imports given as a data URL too.
const asUrl = (source) => `data:text/javascript;base64,${Buffer.from(source).toString("base64")}`;
const layout = await readFile(new URL("./layout.js", import.meta.url), "utf8");
const source = (await readFile(new URL("./layout-store.js", import.meta.url), "utf8"))
  .replace('from "./layout.js"', `from "${asUrl(layout)}"`);
const { createLayoutStore } = await import(asUrl(source));

/** A store over a browser's storage and a Hydra that answers every request. */
function store(asked) {
  const kept = new Map();
  return createLayoutStore({
    localStorage: { getItem: (key) => kept.get(key) ?? null, setItem: (key, value) => kept.set(key, value) },
    fetchImpl: async (_endpoint, init) => {
      asked.push([init.method, init.character]);
      const ok = init.method === "PUT";
      return { status: ok ? 200 : 404, ok, text: async () => "" };
    },
    token: () => "paired",
  });
}

test("each request names the character it is for", async () => {
  const asked = [];
  const layouts = store(asked);
  await layouts.write("GS3:Alice", JSON.stringify({ version: 1 }));
  await layouts.load("GS3:Bob");
  assert.deepEqual(asked, [
    ["PUT", "GS3:Alice"],
    ["GET", "GS3:Bob"],
  ]);
});

/** A store over a browser that will not keep anything: `why` is thrown on
 * every write, as a full or forbidden storage does. */
function refusing(asked, why, token = () => "paired") {
  return createLayoutStore({
    localStorage: {
      getItem: () => null,
      setItem: () => {
        throw why;
      },
    },
    fetchImpl: async (_endpoint, init) => {
      asked.push([init.method, init.character, init.body]);
      const ok = init.method === "PUT";
      return { status: ok ? 200 : 404, ok, text: async () => "" };
    },
    token,
  });
}

for (const [what, why] of [
  ["unavailable", new DOMException("The operation is insecure.", "SecurityError")],
  ["full", new DOMException("The quota has been exceeded.", "QuotaExceededError")],
]) {
  test(`a browser whose storage is ${what} still saves the wide layout with Hydra`, async () => {
    const asked = [];
    const layouts = refusing(asked, why);
    const layout = JSON.stringify({ version: 1, shown: "story" });
    await layouts.write("GS3:Alice", layout);
    assert.equal(asked.length, 1, "sent to Hydra");
    assert.equal(asked[0][0], "PUT");
    assert.deepEqual(JSON.parse(asked[0][2]).layout, JSON.parse(layout));
    assert.deepEqual(JSON.parse(layouts.read("GS3:Alice")), JSON.parse(layout), "held in memory");
  });
}

test("with neither the browser nor Hydra to keep it, a save is refused", async () => {
  const asked = [];
  const layouts = refusing(asked, new Error("full"), () => "");
  await assert.rejects(layouts.write("GS3:Alice", JSON.stringify({ version: 1 })));
  assert.equal(asked.length, 0);
});

test("a save that failed is sent as the layout is loaded again", async () => {
  const kept = new Map();
  const asked = [];
  let up = false;
  const layouts = createLayoutStore({
    localStorage: { getItem: (key) => kept.get(key) ?? null, setItem: (key, value) => kept.set(key, value) },
    fetchImpl: async (_endpoint, init) => {
      if (!up) throw new Error("the connection is down");
      asked.push(init.method);
      const ok = init.method === "PUT";
      return { status: ok ? 200 : 404, ok, text: async () => "" };
    },
    token: () => "paired",
  });
  const layout = { version: 1, shown: "story" };
  await assert.rejects(layouts.write("GS3:Alice", JSON.stringify(layout)));
  // The connection comes back, and the page loads the layout again.
  up = true;
  const loaded = await layouts.load("GS3:Alice");
  assert.deepEqual(asked, ["PUT"], "the save that failed, sent");
  assert.deepEqual(JSON.parse(loaded), layout);
  // Confirmed now: loaded again, Hydra's copy is asked for.
  await layouts.load("GS3:Alice");
  assert.deepEqual(asked, ["PUT", "GET"]);
});

test("a character's sharing is as Hydra last said, and a change keeps what it answers", async () => {
  const envelope = JSON.stringify({ storage_version: 1, revision: 7, layout: { version: 1 } });
  const asked = [];
  const kept = new Map();
  const layouts = createLayoutStore({
    localStorage: { getItem: (key) => kept.get(key) ?? null, setItem: (key, value) => kept.set(key, value) },
    fetchImpl: async (_endpoint, init) => {
      asked.push(init.method);
      const own = init.method === "OWN";
      return { status: 200, ok: true, shared: !own, text: async () => (own ? envelope : "") };
    },
    token: () => "paired",
  });
  assert.equal(layouts.isShared("GS3:Alice"), true, "shared until Hydra says otherwise");
  const layout = await layouts.change("GS3:Alice", "OWN");
  assert.deepEqual(asked, ["OWN"]);
  assert.equal(layouts.isShared("GS3:Alice"), false);
  assert.deepEqual(JSON.parse(layout), { version: 1 });
  assert.deepEqual(JSON.parse(layouts.read("GS3:Alice")), { version: 1 }, "kept here too");
});
