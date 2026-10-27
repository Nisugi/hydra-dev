import assert from "node:assert/strict";
import test from "node:test";

import { LineLog, Lines, clockOf } from "./modules.js";

const line = (text) => ({ kind: "game", runs: [{ text }] });
const texts = (lines) => lines.lines.map((l) => l.runs.map((r) => r.text).join(""));

test("new lines are added after those kept", () => {
  const lines = new Lines();
  lines.take(10, [line("a"), line("b")]);
  lines.take(12, [line("c")]);
  assert.deepEqual(texts(lines), ["a", "b", "c"]);
  assert.equal(lines.first, 10);
});

test("the last line sent again replaces it", () => {
  const lines = new Lines();
  lines.take(0, [line("[Town Square]"), line(">")]);
  const first = lines.lines[0];
  lines.take(1, [line(">look"), line("[Town Square]")]);
  assert.deepEqual(texts(lines), ["[Town Square]", ">look", "[Town Square]"]);
  assert.equal(lines.lines[0], first, "a line kept is the same line");
});

test("lines lost between are marked, and numbering goes on", () => {
  const lines = new Lines();
  lines.take(0, [line("a")]);
  assert.equal(lines.take(5, [line("f")]), true);
  assert.deepEqual(texts(lines), ["a", "— lines were lost here —", "f"]);
  lines.take(6, [line("g")]);
  assert.deepEqual(texts(lines).slice(-2), ["f", "g"]);
  lines.take(6, [line("G")]);
  assert.deepEqual(texts(lines), ["a", "— lines were lost here —", "f", "G"]);
});

test("a story begun again is kept from its new start", () => {
  const lines = new Lines();
  lines.take(50, [line("x")]);
  lines.take(3, [line("y")]);
  assert.deepEqual(texts(lines), ["y"]);
  assert.equal(lines.first, 3);
});

test("at most the limit is kept, the oldest dropped", () => {
  const lines = new Lines(3);
  lines.take(0, [line("a"), line("b"), line("c"), line("d")]);
  assert.deepEqual(texts(lines), ["b", "c", "d"]);
  assert.equal(lines.first, 1);
  lines.take(4, [line("e")]);
  assert.deepEqual(texts(lines), ["c", "d", "e"]);
});

test("a clock reads as one does", () => {
  assert.equal(clockOf(5), "0:05");
  assert.equal(clockOf(245), "4:05");
  assert.equal(clockOf(3750), "1:02:30");
});

/** A log's box, `height` tall over `content` of lines, scrolled to `top`. */
function box(content, height, top) {
  const heard = {};
  return {
    el: {
      scrollHeight: content,
      clientHeight: height,
      scrollTop: top,
      addEventListener: (kind, run) => {
        heard[kind] = run;
      },
    },
    scrolled: () => heard.scroll(),
  };
}

test("a log read at its newest line keeps to it when its box shrinks", () => {
  const { el, scrolled } = box(1000, 400, 600);
  const log = new LineLog(el, () => {});
  scrolled();
  el.clientHeight = 200;
  log.resized();
  assert.equal(el.scrollTop, 1000);
});

test("a log scrolled back stays where the reader left it when its box shrinks", () => {
  const { el, scrolled } = box(1000, 400, 100);
  const log = new LineLog(el, () => {});
  scrolled();
  el.clientHeight = 200;
  log.resized();
  assert.equal(el.scrollTop, 100);
});

test("a picture comes from an https address or a data URI of the four kinds", async () => {
  const { PICTURE_SOURCE } = await import("./modules.js");
  for (const src of [
    "https://example.com/a.png",
    "HTTPS://Example.com/a.png",
    "data:image/png;base64,iVBORw0KGgo=",
    "data:image/webp;base64,UklG",
  ]) {
    assert.equal(PICTURE_SOURCE.test(src), true, src);
  }
  for (const src of [
    "http://example.com/a.png",
    "javascript:alert(1)",
    "data:image/svg+xml;base64,PHN2Zz4=",
    "data:text/html;base64,PGI+",
    "/picture/a.png",
    "",
  ]) {
    assert.equal(PICTURE_SOURCE.test(src), false, src);
  }
});

test("prompts fold as every front end folds them", () => {
  // The same walk as `a_prompt_needs_a_line_read_since_or_a_change` in
  // Hydra's story: the rule is one, kept in two places.
  const el = { addEventListener() {} };
  const log = new LineLog(el, () => {});
  const drawn = (kind, text, visible = true) => {
    const classes = new Set();
    return {
      line: { kind, runs: [{ text }] },
      el: {
        checkVisibility: () => visible,
        classList: { toggle: (name, on) => (on ? classes.add(name) : classes.delete(name)) },
        classes,
      },
    };
  };
  log.drawn = [
    drawn("prompt", ">"),
    drawn("game", "[General] hello", false),
    drawn("game", "   "),
    drawn("prompt", ">"),
    drawn("game", "You swing."),
    drawn("prompt", ">"),
    drawn("prompt", "R>"),
    drawn("prompt", ">"),
    drawn("prompt", ">"),
    drawn("said", "Done."),
    drawn("prompt", ">"),
  ];
  log.foldPrompts();
  const drawnPrompts = log.drawn
    .filter(({ line }) => line.kind === "prompt")
    .map(({ el }) => !el.classes.has("folded"));
  assert.deepEqual(drawnPrompts, [true, false, true, true, true, false, true]);
});
