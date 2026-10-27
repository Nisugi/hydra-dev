// The touch wheel: a character's wheel, held open with the thumb.
//
// Press and hold the puck: the wheel opens round it. Slide toward a slice
// and hold it a moment to choose it -- a folder held opens, Back held goes
// up out of it -- and let go to send the slice chosen. Let go in the
// middle, and nothing is sent. Aiming is the window's own wheel's
// (wheel-core.js, `globalThis.WheelCore`); what a slice sends is read by
// Hydra from the character's files, named by its place.

const RADIUS = 130;
const HOLE = 38;
const SVG = "http://www.w3.org/2000/svg";

export class TouchWheel {
  /**
   * `puck`, the button held to open it; `layer`, the element it is drawn
   * in; `fire(wheel, path)`, a slice sent, by its place.
   */
  constructor(puck, layer, fire) {
    this.puck = puck;
    this.layer = layer;
    this.fire = fire;
    this.wheel = null;
    this.open = null;
    puck.addEventListener("pointerdown", (event) => this.#begin(event));
    puck.addEventListener("pointermove", (event) => this.#move(event));
    puck.addEventListener("pointerup", () => this.#end(true));
    puck.addEventListener("pointercancel", () => this.#end(false));
    puck.addEventListener("contextmenu", (event) => event.preventDefault());
  }

  /** The character's wheel, or none: the puck shows only with one. */
  set(wheel) {
    this.#end(false);
    this.wheel = wheel?.slices?.length ? wheel : null;
    this.puck.hidden = !this.wheel;
  }

  #core() {
    return globalThis.WheelCore;
  }

  /** The slices at `path`, each folder's place in turn. */
  #level(path) {
    let level = this.wheel.slices;
    for (const at of path) level = level[at]?.slices || [];
    return level;
  }

  #view() {
    const { path } = this.open.ui;
    // Each ring its own turn: the wheel's at the top, a folder's inside it.
    const start = path.length
      ? this.#level(path.slice(0, -1))[path[path.length - 1]]?.start || 0
      : this.wheel.start || 0;
    return this.#core().buildWheelView(
      this.#level(path),
      path.length > 0,
      this.wheel.back || "down",
      start,
    );
  }

  #begin(event) {
    if (!this.wheel || !this.#core()) return;
    event.preventDefault();
    this.puck.setPointerCapture?.(event.pointerId);
    const box = this.puck.getBoundingClientRect();
    const margin = RADIUS + 12;
    const cx = Math.min(Math.max(box.left + box.width / 2, margin), window.innerWidth - margin);
    const cy = Math.min(Math.max(box.top + box.height / 2, margin), window.innerHeight - margin);
    this.open = {
      cx,
      cy,
      stick: [0, 0],
      ui: {
        path: [],
        aimed: null,
        candidate: null,
        candidateSince: null,
        rearmUntilCenter: false,
        peakMagnitude: 0,
      },
    };
    this.layer.hidden = false;
    this.#tick();
  }

  #move(event) {
    if (!this.open) return;
    event.preventDefault();
    let x = (event.clientX - this.open.cx) / RADIUS;
    let y = -(event.clientY - this.open.cy) / RADIUS;
    const length = Math.hypot(x, y);
    if (length > 1) {
      x /= length;
      y /= length;
    }
    this.open.stick = [x, y];
  }

  /** Aim one frame, draw, and go on while open: a dwell needs time to pass. */
  #tick() {
    if (!this.open) return;
    const view = this.#view();
    const timing = {
      deadzone: this.wheel.deadzone ?? 0.5,
      aimMs: this.wheel.aim_ms ?? 150,
      navMs: this.wheel.nav_ms ?? 150,
      fireMode: "release",
      edgeThreshold: 0.9,
      retractDelta: 0.1,
    };
    const [x, y] = this.open.stick;
    this.#core().wheelAimStep(this.open.ui, view, timing, x, y, performance.now());
    this.#draw(this.#view());
    requestAnimationFrame(() => this.#tick());
  }

  #end(send) {
    if (!this.open) return;
    const { ui } = this.open;
    if (send && ui.aimed != null) {
      const view = this.#view();
      const real = this.#core().leafRealAt(view, ui.aimed);
      const slice = view.slices[ui.aimed];
      if (real != null && !slice?.none) this.fire(this.wheel.name, [...ui.path, real]);
    }
    this.open = null;
    this.layer.hidden = true;
    this.layer.replaceChildren();
  }

  #draw(view) {
    const { cx, cy, ui } = this.open;
    const point = (degrees, radius) => {
      const at = (degrees * Math.PI) / 180;
      return [cx + radius * Math.sin(at), cy - radius * Math.cos(at)];
    };
    const svg = document.createElementNS(SVG, "svg");
    svg.setAttribute("class", "wheel-svg");
    view.layout.seats.forEach((seat, at) => {
      const slice = view.slices[at];
      const end = seat.startDeg + seat.spanDeg;
      const [ax, ay] = point(seat.startDeg, RADIUS);
      const [bx, by] = point(end, RADIUS);
      const [cx2, cy2] = point(end, HOLE);
      const [dx, dy] = point(seat.startDeg, HOLE);
      const large = seat.spanDeg > 180 ? 1 : 0;
      const wedge = document.createElementNS(SVG, "path");
      wedge.setAttribute(
        "d",
        `M ${ax} ${ay} A ${RADIUS} ${RADIUS} 0 ${large} 1 ${bx} ${by} L ${cx2} ${cy2} A ${HOLE} ${HOLE} 0 ${large} 0 ${dx} ${dy} Z`,
      );
      const state = ui.aimed === at ? "aimed" : ui.candidate === at ? "near" : "";
      wedge.setAttribute("class", `wedge ${state}`);
      if (slice.color) wedge.style.setProperty("--slice", slice.color);
      svg.append(wedge);
      const [lx, ly] = point(seat.startDeg + seat.spanDeg / 2, (RADIUS + HOLE) / 2);
      const label = document.createElementNS(SVG, "text");
      label.setAttribute("x", lx);
      label.setAttribute("y", ly);
      label.setAttribute("class", `wedge-label ${state}`);
      const folder = (slice.slices || []).length ? " ▸" : "";
      label.textContent = `${slice.label}${folder}`;
      svg.append(label);
    });
    const hub = document.createElementNS(SVG, "text");
    hub.setAttribute("x", cx);
    hub.setAttribute("y", cy);
    hub.setAttribute("class", "wheel-hub");
    hub.textContent = ui.aimed != null ? "let go" : ui.path.length ? "▴" : "";
    svg.append(hub);
    this.layer.replaceChildren(svg);
  }
}
