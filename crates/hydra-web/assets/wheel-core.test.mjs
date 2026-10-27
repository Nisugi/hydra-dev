// The page's wheel against the window's truth table: the same golden file
// drives hydra-board's pad/wheel.rs, so the two aim alike.
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { createRequire } from "node:module";
import test from "node:test";

const require = createRequire(import.meta.url);
const core = require("./wheel-core.js");
const golden = JSON.parse(
  await readFile(new URL("../../hydra-board/src/pad/wheel/golden.json", import.meta.url), "utf8"),
);

const leaf = (label) => ({ label, command: label, slices: [] });

function mod360(degrees) {
  return ((degrees % 360) + 360) % 360;
}

test("where a stick points on a ring", () => {
  for (const c of golden.geometry) {
    const view = core.buildWheelView(Array.from({ length: c.count }, () => leaf("s")), false, "down", 0);
    assert.equal(core.seatAtWithInner(c.x, c.yUp, view, c.deadzone), c.expect, JSON.stringify(c));
  }
});

test("where Back sits in a folder", () => {
  for (const c of golden.back_placement) {
    const real = Array.from({ length: c.realCount }, (_, at) => leaf(`s${at}`));
    const view = core.buildWheelView(real, true, c.anchor, 0);
    assert.equal(view.realIndex[view.realIndex.length - 1], null, "Back last");
    const back = view.layout.seats[view.layout.seats.length - 1];
    const centre = mod360(back.startDeg + back.spanDeg / 2);
    const gap = Math.min(mod360(centre - c.expectBackCenterDeg), mod360(c.expectBackCenterDeg - centre));
    assert.ok(gap < 1e-2, `${JSON.stringify(c)}: ${centre}`);
  }
});

test("every aiming scenario, frame by frame", () => {
  for (const c of golden.scenarios) {
    const ring = c.ring;
    const real = ring.labels.map((label, at) => {
      const slice = (ring.folders || []).includes(at)
        ? { label, command: "", slices: [leaf("child")] }
        : leaf(label);
      if ((ring.backs || []).includes(at)) {
        slice.back = true;
        slice.command = "";
      }
      if (ring.spans && ring.spans[at] != null) slice.span = ring.spans[at];
      if (ring.inner && ring.inner[at] != null) slice.inner = ring.inner[at];
      return slice;
    });
    const view = core.buildWheelView(real, !!ring.inFolder, ring.anchor || "down", 0);
    const timing = {
      deadzone: 0.5,
      aimMs: 150,
      navMs: 150,
      fireMode: c.fireMode || "release",
      edgeThreshold: 0.9,
      retractDelta: 0.1,
    };
    const ui = {
      path: [...(c.initialPath || [])],
      aimed: null,
      candidate: null,
      candidateSince: null,
      rearmUntilCenter: c.initialRearm === true,
      peakMagnitude: 0,
    };
    let fired = null;
    for (const frame of c.frames) {
      const step = core.wheelAimStep(ui, view, timing, frame.x, frame.y, frame.t);
      if (step.fire != null) {
        fired = step.fire;
        break;
      }
    }
    const want = c.expect;
    if ("fired" in want) assert.equal(fired, want.fired, `${c.name}: fired`);
    if ("aimed" in want) assert.equal(ui.aimed, want.aimed, `${c.name}: aimed`);
    if ("path" in want) assert.deepEqual(ui.path, want.path, `${c.name}: path`);
    if ("releaseReal" in want) {
      const got = ui.aimed == null ? null : core.leafRealAt(view, ui.aimed);
      assert.equal(got, want.releaseReal, `${c.name}: releaseReal`);
    }
  }
});

test("a folder's own turn turns its ring further than Back places it", () => {
  const inside = [leaf("a"), leaf("b"), leaf("c")];
  const placed = core.buildWheelView(inside, true, "down", 0);
  const turned = core.buildWheelView(inside, true, "down", 30);
  placed.layout.seats.forEach((seat, at) => {
    const moved = mod360(turned.layout.seats[at].startDeg - seat.startDeg);
    assert.ok(Math.abs(moved - 30) < 0.01, `seat ${at}: ${moved}`);
  });
});
