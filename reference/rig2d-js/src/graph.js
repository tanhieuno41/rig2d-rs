// rig2d — graph view: value/time curve editor for the animation channels.
// Same data as the dopesheet (the timeline key arrays), a different projection:
// horizontal = time, vertical = value, with draggable bezier handles.
import { evalProp, clamp } from "./runtime.js";

const GUTTER = 148;
const RULER = 18;
const HIT = 7;

export class Graph {
  constructor(canvas, app) {
    this.canvas = canvas;
    this.ctx = canvas.getContext("2d");
    this.app = app;
    this.w = 1;
    this.h = 1;
    this.rowH = 62;
    this.scrollY = 0;
    this.drag = null;
    this.hover = null;
    this.rows = [];
    this.bindInput();
    new ResizeObserver(() => this.resize()).observe(canvas.parentElement || canvas);
  }

  get state() { return this.app.state; }
  get fps() { return this.app.fps; }

  // Channels of the selected objects, or every channel when nothing is selected.
  visibleChannels() {
    const channels = this.app.channels();
    const owned = new Set(this.state.selection.items.map((i) => i.name));
    if (!owned.size) return channels;
    const filtered = channels.filter((c) => owned.has(c.label.split(" · ")[0].split("/")[0]));
    return filtered.length ? filtered : channels;
  }

  resize() {
    const dpr = window.devicePixelRatio || 1;
    const rect = this.canvas.getBoundingClientRect();
    this.w = Math.max(1, Math.round(rect.width));
    this.h = Math.max(1, Math.round(rect.height));
    this.canvas.width = Math.round(this.w * dpr);
    this.canvas.height = Math.round(this.h * dpr);
    this.render();
  }

  layout() {
    const channels = this.visibleChannels();
    const end = Math.max(this.state.loopEnd || 0, this.app.animationEnd(), 1);
    const plotW = Math.max(40, this.w - GUTTER - 10);
    const ppf = plotW / (end * this.fps + 1);
    this.rows = channels.map((c, i) => {
      const values = [];
      for (const prop of c.props) for (const k of c.keys) if (typeof k[prop] === "number") values.push(k[prop]);
      let min = values.length ? Math.min(...values) : -1;
      let max = values.length ? Math.max(...values) : 1;
      if (max - min < 1e-6) {
        min -= 1;
        max += 1;
      }
      if (min > 0 && min < (max - min)) min = 0;
      if (max < 0 && -max < (max - min)) max = 0;
      const pad = (max - min) * 0.12;
      const y = RULER + i * this.rowH - this.scrollY;
      return { channel: c, i, y, h: this.rowH, min: min - pad, max: max + pad, end };
    });
    this.ppf = ppf;
    this.end = end;
    return this.rows;
  }

  toX(time) { return GUTTER + time * this.fps * this.ppf; }
  toTime(x) { return (x - GUTTER) / (this.fps * this.ppf); }
  toY(row, value) { return row.y + row.h - ((value - row.min) / (row.max - row.min)) * (row.h - 14) - 7; }
  toValue(row, y) { return row.min + ((row.y + row.h - 7 - y) / (row.h - 14)) * (row.max - row.min); }

  render() {
    const ctx = this.ctx;
    const dpr = window.devicePixelRatio || 1;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, this.w, this.h);
    ctx.fillStyle = "#1f2225";
    ctx.fillRect(0, 0, this.w, this.h);
    const rows = this.layout();
    this.drawRuler(ctx);
    if (!rows.length) {
      ctx.fillStyle = "#8b9298";
      ctx.font = "12px monospace";
      ctx.fillText("no channels — select a bone or slot with keys", GUTTER, RULER + 20);
      return;
    }
    for (const row of rows) {
      if (row.y + row.h < RULER || row.y > this.h) continue;
      this.drawRow(ctx, row);
    }
    const [px] = [this.toX(this.state.time)];
    ctx.strokeStyle = "#7fd4ff";
    ctx.beginPath();
    ctx.moveTo(px + 0.5, RULER);
    ctx.lineTo(px + 0.5, this.h);
    ctx.stroke();
  }

  drawRuler(ctx) {
    const stepFrames = Math.max(1, Math.round((60 / this.ppf) | 0) || Math.ceil(5 / this.ppf));
    ctx.fillStyle = "#26292c";
    ctx.fillRect(0, 0, this.w, RULER);
    ctx.font = "10px monospace";
    const total = Math.ceil(this.end * this.fps) + 1;
    for (let f = 0; f <= total; f += stepFrames) {
      const x = this.toX(f / this.fps);
      if (x > this.w) break;
      ctx.strokeStyle = f % (stepFrames * 5) === 0 ? "#555" : "#333";
      ctx.beginPath();
      ctx.moveTo(x + 0.5, f % (stepFrames * 5) === 0 ? 4 : 10);
      ctx.lineTo(x + 0.5, RULER);
      ctx.stroke();
      if (f % (stepFrames * 5) === 0) {
        ctx.fillStyle = "#8b9298";
        ctx.fillText(String(f), x + 2, 10);
      }
    }
    ctx.strokeStyle = "#34383c";
    ctx.beginPath();
    ctx.moveTo(0, RULER + 0.5);
    ctx.lineTo(this.w, RULER + 0.5);
    ctx.stroke();
  }

  drawRow(ctx, row) {
    const { channel: c } = row;
    ctx.save();
    ctx.beginPath();
    ctx.rect(GUTTER, row.y, this.w - GUTTER, row.h);
    ctx.clip();
    ctx.fillStyle = row.i % 2 ? "#22262a" : "#1f2225";
    ctx.fillRect(GUTTER, row.y, this.w - GUTTER, row.h);
    // zero line
    if (row.min < 0 && row.max > 0) {
      const zy = this.toY(row, 0);
      ctx.strokeStyle = "#33383d";
      ctx.beginPath();
      ctx.moveTo(GUTTER, zy + 0.5);
      ctx.lineTo(this.w, zy + 0.5);
      ctx.stroke();
    }
    const colours = ["#7fd4ff", "#ffd479", "#9dff7f"];
    c.props.forEach((prop, pi) => {
      const colour = colours[pi % colours.length];
      ctx.strokeStyle = colour;
      ctx.lineWidth = 1.4;
      ctx.beginPath();
      for (let x = GUTTER; x <= this.w; x += 2) {
        const v = evalProp(c.keys, prop, this.toTime(x));
        if (v === undefined || typeof v !== "number") continue;
        const y = this.toY(row, v);
        x === GUTTER ? ctx.moveTo(x, y) : ctx.lineTo(x, y);
      }
      ctx.stroke();
      // key points
      for (const k of c.keys) {
        if (typeof k[prop] !== "number") continue;
        const x = this.toX(k.time);
        const y = this.toY(row, k[prop]);
        const sel = this.isSelected(c, k, prop);
        ctx.fillStyle = sel ? "#ffffff" : colour;
        ctx.beginPath();
        ctx.arc(x, y, sel ? 4 : 3, 0, 7);
        ctx.fill();
        if (sel && Array.isArray(k.curve) && c.props.length) this.drawHandles(ctx, row, c, k, prop, pi);
      }
    });
    ctx.restore();
    // label gutter
    ctx.fillStyle = this.isChannelSelected(c) ? "#7fd4ff" : "#8b9298";
    ctx.font = "11px monospace";
    ctx.fillText(c.label, 6, row.y + 14);
    ctx.fillStyle = "#6b7278";
    ctx.fillText(`${row.min.toFixed(1)} … ${row.max.toFixed(1)}`, 6, row.y + row.h - 6);
    ctx.strokeStyle = "#2c3033";
    ctx.beginPath();
    ctx.moveTo(0, row.y + row.h + 0.5);
    ctx.lineTo(this.w, row.y + row.h + 0.5);
    ctx.stroke();
  }

  drawHandles(ctx, row, c, k, prop, pi) {
    const i = c.keys.indexOf(k);
    const next = c.keys[i + 1];
    if (!next || typeof next[prop] !== "number") return;
    const [x0, y0] = [this.toX(k.time), this.toY(row, k[prop])];
    const [x1, y1] = [this.toX(next.time), this.toY(row, next[prop])];
    const [cx1, cy1, cx2, cy2] = k.curve;
    const h1 = [x0 + (x1 - x0) * cx1, y0 + (y1 - y0) * cy1];
    const h2 = [x0 + (x1 - x0) * cx2, y0 + (y1 - y0) * cy2];
    ctx.strokeStyle = "rgba(255,255,255,.45)";
    ctx.lineWidth = 1;
    for (const h of [h1, h2]) {
      ctx.beginPath();
      ctx.moveTo(h === h1 ? x0 : x1, h === h1 ? y0 : y1);
      ctx.lineTo(h[0], h[1]);
      ctx.stroke();
      ctx.fillStyle = "#e6e6e6";
      ctx.beginPath();
      ctx.arc(h[0], h[1], 3, 0, 7);
      ctx.fill();
    }
  }

  isSelected(c, k, prop) {
    return this.state.selectedKeys.some((s) => s.channel === c.label && Math.abs(s.time - k.time) < 1e-6 && (!s.prop || s.prop === prop));
  }
  isChannelSelected(c) {
    const owner = c.label.split(" · ")[0].split("/")[0];
    return this.state.selection.items.some((i) => i.name === owner);
  }

  // --- hit testing ---------------------------------------------------------
  pick(x, y) {
    for (const row of this.rows) {
      if (y < row.y || y > row.y + row.h) continue;
      const c = row.channel;
      // handles first, they sit on top
      for (const k of c.keys) {
        if (!this.isSelected(c, k, null) || !Array.isArray(k.curve)) continue;
        const i = c.keys.indexOf(k);
        const next = c.keys[i + 1];
        if (!next) continue;
        for (const prop of c.props) {
          if (typeof k[prop] !== "number" || typeof next[prop] !== "number") continue;
          const [x0, y0] = [this.toX(k.time), this.toY(row, k[prop])];
          const [x1, y1] = [this.toX(next.time), this.toY(row, next[prop])];
          const pts = [
            [x0 + (x1 - x0) * k.curve[0], y0 + (y1 - y0) * k.curve[1], 0],
            [x0 + (x1 - x0) * k.curve[2], y0 + (y1 - y0) * k.curve[3], 1],
          ];
          for (const [hx, hy, which] of pts)
            if (Math.hypot(hx - x, hy - y) <= HIT) return { kind: "handle", row, key: k, prop, which };
        }
      }
      for (const k of c.keys)
        for (const prop of c.props) {
          if (typeof k[prop] !== "number") continue;
          const kx = this.toX(k.time);
          const ky = this.toY(row, k[prop]);
          if (Math.hypot(kx - x, ky - y) <= HIT) return { kind: "key", row, key: k, prop };
        }
      if (x > GUTTER) {
        const prop = c.props.find((p) => c.keys.some((k) => typeof k[p] === "number")) || c.props[0];
        return { kind: "row", row, prop, time: this.toTime(x), value: this.toValue(row, y) };
      }
    }
    return null;
  }

  // --- input ---------------------------------------------------------------
  bindInput() {
    const c = this.canvas;
    c.addEventListener("pointerdown", (e) => {
      const [x, y] = this.mouse(e);
      const hit = this.pick(x, y);
      if (!hit) return;
      this.canvas.setPointerCapture?.(e.pointerId);
      if (hit.kind === "key") {
        this.app.selectChannel(hit.row.channel);
        this.state.selectedKeys = [{ channel: hit.row.channel.label, time: hit.key.time, prop: hit.prop }];
        this.app.pushUndo();
        this.drag = { kind: "key", ...hit, startX: x, startY: y, time: hit.key.time, value: hit.key[hit.prop] };
      } else if (hit.kind === "handle") {
        this.app.selectChannel(hit.row.channel);
        this.app.pushUndo();
        this.drag = { kind: "handle", ...hit, startX: x, startY: y, curve: [...hit.key.curve] };
      } else {
        this.app.selectChannel(hit.row.channel);
        if (e.shiftKey) this.app.graphAddKey(hit.row.channel.label, hit.time, hit.prop, hit.value);
        else this.app.seek(hit.time);
      }
      this.render();
    });
    c.addEventListener("pointermove", (e) => {
      const [x, y] = this.mouse(e);
      if (!this.drag) {
        this.hover = this.pick(x, y);
        this.canvas.style.cursor = this.hover ? (this.hover.kind === "row" ? "crosshair" : "move") : "default";
        return;
      }
      const d = this.drag;
      if (d.kind === "key") {
        const time = Math.max(0, d.time + (x - d.startX) / (this.fps * this.ppf));
        const value = d.value + (d.startY - y) / (d.row.h - 14) * (d.row.max - d.row.min);
        this.app.graphMoveKey(d.row.channel.label, d.time, time, d.prop, value);
        d.time = Math.round(time * this.fps) / this.fps;
        d.value = value;
        this.state.selectedKeys = [{ channel: d.row.channel.label, time: d.time, prop: d.prop }];
      } else if (d.kind === "handle") {
        const i = d.row.channel.keys.indexOf(d.key);
        const next = d.row.channel.keys[i + 1];
        const [x0, y0] = [this.toX(d.key.time), this.toY(d.row, d.key[d.prop])];
        const [x1, y1] = [this.toX(next.time), this.toY(d.row, next[d.prop])];
        const cx = clamp((x - x0) / (x1 - x0 || 1), 0, 1);
        const cy = clamp((y - y0) / (y1 - y0 || 1), -6, 6);
        d.key.curve = d.which === 0 ? [cx, cy, d.curve[2], d.curve[3]] : [d.curve[0], d.curve[1], cx, cy];
      }
      this.render();
    });
    window.addEventListener("pointerup", () => {
      if (!this.drag) return;
      this.drag = null;
      this.app.afterGraphEdit();
    });
    c.addEventListener("contextmenu", (e) => {
      e.preventDefault();
      const [x, y] = this.mouse(e);
      const hit = this.pick(x, y);
      if (hit?.kind === "key") this.app.graphDeleteKey(hit.row.channel.label, hit.key.time);
    });
    c.addEventListener("wheel", (e) => {
      e.preventDefault();
      const maxScroll = Math.max(0, this.rows.length * this.rowH + RULER - this.h);
      this.scrollY = clamp(this.scrollY + e.deltaY, 0, maxScroll);
      this.render();
    }, { passive: false });
  }

  mouse(e) {
    const r = this.canvas.getBoundingClientRect();
    return [e.clientX - r.left, e.clientY - r.top];
  }
}
