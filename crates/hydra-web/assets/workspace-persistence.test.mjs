import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";

// The store, with the layout module it imports given as a data URL too.
const asUrl = (source) => `data:text/javascript;base64,${Buffer.from(source).toString("base64")}`;
const layout = await readFile(new URL("./layout.js", import.meta.url), "utf8");
const source = (await readFile(new URL("./workspace-persistence.js", import.meta.url), "utf8"))
  .replace('from "./layout.js"', `from "${asUrl(layout)}"`);
const { createDesktopWorkspaceStore } = await import(asUrl(source));

/** A store over a browser's storage and a Hydra that answers every request. */
function store(asked) {
  const kept = new Map();
  return createDesktopWorkspaceStore({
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
  const workspace = store(asked);
  await workspace.write("GS3:Alice", JSON.stringify({ version: 1 }));
  await workspace.load("GS3:Bob");
  assert.deepEqual(asked, [
    ["PUT", "GS3:Alice"],
    ["GET", "GS3:Bob"],
  ]);
});
