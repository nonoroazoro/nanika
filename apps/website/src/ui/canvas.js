import * as THREE from "three";
import { SYSTEM_FONT } from "../config/i18n.js";

export const CARD_WIDTH = 360;
export const CARD_HEIGHT = 216;
export const FLAVOR_TOP = 174;

export const assetImages = {};

/**
 * Preload an icon image asynchronously for crisp Retina CanvasTextures.
 * @param key Cache slot key in {@link assetImages}.
 * @param src Relative asset URL resolved against document base URI.
 * @param onReady Callback invoked once decoded.
 */
export function loadAssetImage(key, src, onReady) {
  const img = new Image();
  img.decoding = "async";
  img.onload = () => {
    assetImages[key] = img;
    onReady();
  };
  img.src = src;
}

/**
 * Create an sRGB {@link THREE.CanvasTexture} paired with an on-demand redraw callback.
 * @param width Backing canvas width in pixels.
 * @param height Backing canvas height in pixels.
 * @param drawFn Painter receiving `(ctx, width, height)`.
 */
export function makeCanvasTex(width, height, drawFn) {
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const ctx = canvas.getContext("2d");
  const tex = new THREE.CanvasTexture(canvas);
  tex.colorSpace = THREE.SRGBColorSpace;
  tex.anisotropy = 4;
  const redraw = () => {
    ctx.clearRect(0, 0, width, height);
    drawFn(ctx, width, height);
    tex.needsUpdate = true;
  };
  redraw();
  return { tex, redraw };
}

/**
 * Build a centered extruded rounded slab geometry for 3D glass artifacts.
 * @param w Slab width in world units.
 * @param h Slab height in world units.
 * @param r Corner radius.
 * @param depth Extrusion thickness.
 * @param bevel Bevel thickness and size.
 */
export function createBeveledSlabGeo(w, h, r, depth = 0.06, bevel = 0.02) {
  const shape = _createRoundedBoxShape(w - bevel * 2, h - bevel * 2, Math.max(0, r - bevel));
  const geo = new THREE.ExtrudeGeometry(shape, {
    depth,
    bevelEnabled: true,
    bevelThickness: bevel,
    bevelSize: bevel,
    bevelSegments: 3,
    curveSegments: 8
  });
  geo.center();
  return geo;
}

/**
 * Trace an octagonal chamfered rectangle subpath on `ctx`.
 */
export function chamferRectPath(ctx, x, y, w, h, cut) {
  const c = Math.min(cut, w / 2, h / 2);
  ctx.beginPath();
  ctx.moveTo(x + c, y);
  ctx.lineTo(x + w - c, y);
  ctx.lineTo(x + w, y + c);
  ctx.lineTo(x + w, y + h - c);
  ctx.lineTo(x + w - c, y + h);
  ctx.lineTo(x + c, y + h);
  ctx.lineTo(x, y + h - c);
  ctx.lineTo(x, y + c);
  ctx.closePath();
}

/**
 * Trace a pointed hexagonal ribbon plaque subpath on `ctx`.
 */
export function pointedRibbonPath(ctx, x, y, w, h, tipW) {
  const tw = Math.min(tipW, w * 0.25);
  const cy = y + h / 2;
  ctx.beginPath();
  ctx.moveTo(x, cy);
  ctx.lineTo(x + tw, y);
  ctx.lineTo(x + w - tw, y);
  ctx.lineTo(x + w, cy);
  ctx.lineTo(x + w - tw, y + h);
  ctx.lineTo(x + tw, y + h);
  ctx.closePath();
}

/**
 * Trace a four-point starlight glint subpath centered at `(cx, cy)`.
 */
export function drawFourPointStar(ctx, cx, cy, rOuter, rInner) {
  ctx.beginPath();
  for (let i = 0; i < 8; i++) {
    const r = i % 2 === 0 ? rOuter : rInner;
    const a = (i * Math.PI) / 4 - Math.PI / 2;
    const px = cx + Math.cos(a) * r;
    const py = cy + Math.sin(a) * r;
    if (i === 0) ctx.moveTo(px, py);
    else ctx.lineTo(px, py);
  }
  ctx.closePath();
}

/**
 * Trace a cardinal diamond subpath centered at `(cx, cy)` with radius `r`.
 */
export function drawDiamond(ctx, cx, cy, r) {
  ctx.beginPath();
  ctx.moveTo(cx, cy - r);
  ctx.lineTo(cx + r, cy);
  ctx.lineTo(cx, cy + r);
  ctx.lineTo(cx - r, cy);
  ctx.closePath();
}

/**
 * Paint a chamfered JRPG glass HUD charm plate with champagne-gold corner filigree.
 */
export function drawAnimeHudPlate(ctx, w, h, accentHex = "#7dd3fc") {
  const pad = 4;
  const pw = w - pad * 2;
  const ph = h - pad * 2;
  const cut = Math.round(ph * 0.26);

  chamferRectPath(ctx, pad, pad, pw, ph, cut);
  const bg = ctx.createLinearGradient(0, pad, 0, h - pad);
  bg.addColorStop(0, "rgba(18, 25, 58, 0.78)");
  bg.addColorStop(1, "rgba(10, 14, 36, 0.86)");
  ctx.fillStyle = bg;
  ctx.fill();

  ctx.save();
  ctx.clip();
  const sheen = ctx.createLinearGradient(0, pad, 0, pad + ph * 0.55);
  sheen.addColorStop(0, "rgba(186, 230, 253, 0.14)");
  sheen.addColorStop(1, "rgba(255, 255, 255, 0)");
  ctx.fillStyle = sheen;
  ctx.fillRect(pad, pad, pw, ph * 0.55);
  ctx.restore();

  const frameGrad = ctx.createLinearGradient(pad, 0, w - pad, 0);
  frameGrad.addColorStop(0, "rgba(244, 213, 141, 0.75)");
  frameGrad.addColorStop(0.5, accentHex);
  frameGrad.addColorStop(1, "rgba(244, 213, 141, 0.75)");
  chamferRectPath(ctx, pad, pad, pw, ph, cut);
  ctx.lineWidth = 2.2;
  ctx.strokeStyle = frameGrad;
  ctx.stroke();

  chamferRectPath(ctx, pad + 5, pad + 5, pw - 10, ph - 10, Math.max(4, cut - 4));
  ctx.lineWidth = 1;
  ctx.strokeStyle = "rgba(255, 247, 219, 0.18)";
  ctx.stroke();

  const cornerCol = "#f4d58d";
  ctx.strokeStyle = cornerCol;
  ctx.lineWidth = 2.8;
  ctx.beginPath();
  ctx.moveTo(pad, pad + cut + 10);
  ctx.lineTo(pad, pad + cut);
  ctx.lineTo(pad + cut, pad);
  ctx.lineTo(pad + cut + 12, pad);
  ctx.moveTo(w - pad, h - pad - cut - 10);
  ctx.lineTo(w - pad, h - pad - cut);
  ctx.lineTo(w - pad - cut, h - pad);
  ctx.lineTo(w - pad - cut - 12, h - pad);
  ctx.stroke();

  ctx.fillStyle = cornerCol;
  drawDiamond(ctx, pad + 8, h / 2, 3.2);
  ctx.fill();
  drawDiamond(ctx, w - pad - 8, h / 2, 3.2);
  ctx.fill();
}

/**
 * Paint the Windows or Apple platform glyph on the primary download plaque.
 */
export function drawOsMark(ctx, os, x, y, size, color) {
  ctx.save();
  ctx.fillStyle = color;
  ctx.translate(x, y);
  if (os === "win") {
    const g = size * 0.1;
    const cell = (size - g) / 2;
    ctx.fillRect(0, 0, cell, cell);
    ctx.fillRect(cell + g, 0, cell, cell);
    ctx.fillRect(0, cell + g, cell, cell);
    ctx.fillRect(cell + g, cell + g, cell, cell);
  } else {
    ctx.scale(size / 24, size / 24);
    const p = new Path2D(
      "M16.37 12.63c-.03-2.55 2.08-3.78 2.18-3.84-1.19-1.74-3.03-1.98-3.68-2-1.55-.16-3.06.93-3.85.93-.8 0-2.01-.91-3.31-.88-1.68.02-3.24.99-4.1 2.5-1.77 3.07-.45 7.61 1.25 10.09.85 1.21 1.84 2.57 3.14 2.52 1.27-.05 1.75-.81 3.29-.81 1.53 0 1.97.81 3.3.78 1.37-.02 2.23-1.22 3.06-2.44.99-1.41 1.39-2.8 1.41-2.87-.03-.01-2.66-1.02-2.69-3.98ZM13.84 5.21c.69-.85 1.16-2.01 1.03-3.18-1 .04-2.23.67-2.94 1.51-.63.73-1.2 1.93-1.05 3.07 1.12.09 2.27-.56 2.96-1.4Z"
    );
    ctx.fill(p);
  }
  ctx.restore();
}

/**
 * Paint the GitHub mark inside the top-right repository charm.
 */
export function drawGitHubMark(ctx, x, y, size, color) {
  ctx.save();
  ctx.fillStyle = color;
  ctx.translate(x, y);
  ctx.scale(size / 24, size / 24);
  const p = new Path2D(
    "M12 .5C5.65.5.5 5.65.5 12c0 5.08 3.29 9.39 7.86 10.91.57.11.78-.25.78-.55 0-.27-.01-1.17-.02-2.12-3.2.7-3.87-1.36-3.87-1.36-.52-1.33-1.28-1.68-1.28-1.68-1.05-.72.08-.7.08-.7 1.16.08 1.77 1.19 1.77 1.19 1.03 1.76 2.7 1.25 3.36.96.1-.75.4-1.25.73-1.54-2.55-.29-5.24-1.28-5.24-5.68 0-1.26.45-2.29 1.19-3.1-.12-.29-.52-1.46.11-3.05 0 0 .97-.31 3.18 1.18a11 11 0 0 1 5.78 0c2.2-1.49 3.17-1.18 3.17-1.18.63 1.59.23 2.76.11 3.05.74.81 1.19 1.84 1.19 3.1 0 4.41-2.69 5.38-5.26 5.67.41.36.78 1.06.78 2.14 0 1.54-.01 2.79-.01 3.17 0 .31.21.67.79.55A11.51 11.51 0 0 0 23.5 12C23.5 5.65 18.35.5 12 .5Z"
  );
  ctx.fill(p);
  ctx.restore();
}

/**
 * Paint the top-left Nanika jewel crest and bilingual wordmark.
 */
export function drawBrand(ctx) {
  const goldCol = "#f4d58d";
  const emblemCx = 78;
  const emblemCy = 84;

  const crestGlow = ctx.createRadialGradient(emblemCx, emblemCy, 8, emblemCx, emblemCy, 66);
  crestGlow.addColorStop(0, "rgba(125, 211, 252, 0.34)");
  crestGlow.addColorStop(0.52, "rgba(244, 213, 141, 0.14)");
  crestGlow.addColorStop(1, "rgba(0, 0, 0, 0)");
  ctx.fillStyle = crestGlow;
  ctx.beginPath();
  ctx.arc(emblemCx, emblemCy, 66, 0, Math.PI * 2);
  ctx.fill();

  ctx.strokeStyle = "rgba(125, 211, 252, 0.34)";
  ctx.lineWidth = 1.4;
  for (const [a0, a1] of [
    [-1.24, -0.33],
    [0.33, 1.24],
    [1.9, 2.81],
    [-2.81, -1.9]
  ]) {
    ctx.beginPath();
    ctx.arc(emblemCx, emblemCy, 56, a0, a1);
    ctx.stroke();
  }

  drawDiamond(ctx, emblemCx, emblemCy, 50);
  const jewelFill = ctx.createRadialGradient(emblemCx - 8, emblemCy - 14, 4, emblemCx, emblemCy, 52);
  jewelFill.addColorStop(0, "#1d2d70");
  jewelFill.addColorStop(0.62, "#0d1438");
  jewelFill.addColorStop(1, "#070b20");
  ctx.fillStyle = jewelFill;
  ctx.fill();

  ctx.save();
  ctx.clip();
  const topGlass = ctx.createLinearGradient(0, emblemCy - 50, 0, emblemCy + 6);
  topGlass.addColorStop(0, "rgba(186, 230, 253, 0.22)");
  topGlass.addColorStop(1, "rgba(186, 230, 253, 0)");
  ctx.fillStyle = topGlass;
  ctx.fillRect(emblemCx - 52, emblemCy - 52, 104, 58);
  ctx.restore();

  const dGrad = ctx.createLinearGradient(emblemCx - 50, emblemCy - 50, emblemCx + 50, emblemCy + 50);
  dGrad.addColorStop(0, "#fff7db");
  dGrad.addColorStop(0.35, goldCol);
  dGrad.addColorStop(0.7, "#7dd3fc");
  dGrad.addColorStop(1, goldCol);
  drawDiamond(ctx, emblemCx, emblemCy, 50);
  ctx.lineWidth = 2.6;
  ctx.strokeStyle = dGrad;
  ctx.stroke();

  drawDiamond(ctx, emblemCx, emblemCy, 42);
  ctx.lineWidth = 1.2;
  ctx.strokeStyle = "rgba(255, 247, 219, 0.28)";
  ctx.stroke();

  ctx.fillStyle = goldCol;
  for (const [sx, sy] of [
    [emblemCx, emblemCy - 50],
    [emblemCx, emblemCy + 50],
    [emblemCx - 50, emblemCy],
    [emblemCx + 50, emblemCy]
  ]) {
    drawDiamond(ctx, sx, sy, 4.6);
    ctx.fill();
  }

  _drawNanikaRibbonN(ctx, emblemCx, emblemCy, 36);

  ctx.fillStyle = "#bae6fd";
  drawFourPointStar(ctx, emblemCx + 42, emblemCy - 36, 7.5, 2.4);
  ctx.fill();
  ctx.fillStyle = goldCol;
  drawFourPointStar(ctx, emblemCx - 42, emblemCy + 34, 5.5, 1.8);
  ctx.fill();

  const textX = 148;
  const lineY = 92;
  const lineGrad = ctx.createLinearGradient(128, lineY, 580, lineY);
  lineGrad.addColorStop(0, goldCol);
  lineGrad.addColorStop(0.38, "#7dd3fc");
  lineGrad.addColorStop(1, "rgba(125, 211, 252, 0)");
  ctx.strokeStyle = lineGrad;
  ctx.lineWidth = 2.2;
  ctx.beginPath();
  ctx.moveTo(128, lineY);
  ctx.lineTo(580, lineY);
  ctx.stroke();

  ctx.strokeStyle = goldCol;
  ctx.lineWidth = 1.6;
  drawDiamond(ctx, 148, lineY, 4.2);
  ctx.stroke();
  ctx.fillStyle = goldCol;
  drawFourPointStar(ctx, 408, lineY, 6.2, 2.1);
  ctx.fill();

  ctx.save();
  ctx.font = `700 50px ${SYSTEM_FONT}`;
  ctx.textAlign = "left";
  ctx.textBaseline = "middle";
  ctx.shadowColor = "rgba(125, 211, 252, 0.42)";
  ctx.shadowBlur = 12;
  const titleGrad = ctx.createLinearGradient(0, 32, 0, 80);
  titleGrad.addColorStop(0, "#ffffff");
  titleGrad.addColorStop(0.65, "#e0f2fe");
  titleGrad.addColorStop(1, "#bae6fd");
  ctx.fillStyle = titleGrad;
  ctx.fillText("Nanika", textX, 58);
  ctx.restore();

  ctx.save();
  ctx.font = `600 22px "SF Pro Display", "Hiragino Kaku Gothic ProN", "Hiragino Sans", "Yu Gothic UI", sans-serif`;
  ctx.textAlign = "left";
  ctx.textBaseline = "middle";
  ctx.shadowColor = "rgba(244, 114, 182, 0.25)";
  ctx.shadowBlur = 8;
  ctx.fillStyle = "#f6cfe6";
  ctx.fillText("✦  ナ ニ カ", textX, 120);
  ctx.restore();
}

/**
 * Paint the relic icon emblem inside the floating JRPG lore card.
 */
export function drawItemEmblem(ctx, key, tint) {
  ctx.save();
  ctx.translate(44, 42);
  ctx.strokeStyle = tint;
  ctx.fillStyle = tint;
  ctx.lineWidth = 1.25;
  ctx.lineJoin = "round";
  ctx.lineCap = "round";
  drawDiamond(ctx, 0, 0, 26);
  ctx.fillStyle = "#080e26c9";
  ctx.fill();
  ctx.stroke();
  ctx.shadowColor = tint;
  ctx.shadowBlur = 12;
  ctx.fillStyle = tint;
  if (key === "perf") {
    ctx.rotate(-0.45);
    ctx.beginPath();
    ctx.arc(0, 0, 13, 0.44 * Math.PI, 1.56 * Math.PI);
    ctx.bezierCurveTo(-8, -9, -8, 9, 2.44, 12.77);
    ctx.fill();
    drawFourPointStar(ctx, 5, -1, 8, 2);
    ctx.fill();
  } else if (key === "apps") {
    for (let i = 0; i < 3; i++) {
      ctx.beginPath();
      ctx.moveTo(0, 0);
      ctx.lineTo(0, 15);
      ctx.lineTo(13, 7.5);
      ctx.lineTo(13, -7.5);
      ctx.stroke();
      ctx.rotate((Math.PI * 2) / 3);
    }
  } else {
    const sun = key === "ai";
    const count = sun ? 12 : 6;
    if (sun) {
      ctx.beginPath();
      ctx.arc(0, 0, 7.5, 0, Math.PI * 2);
      ctx.stroke();
    }
    for (let i = 0; i < count; i++) {
      ctx.beginPath();
      ctx.moveTo(0, sun ? 10 : 0);
      ctx.lineTo(0, sun && i % 2 ? 12 : 16);
      if (!sun) {
        ctx.moveTo(-4, 12);
        ctx.lineTo(0, 8);
        ctx.lineTo(4, 12);
      }
      ctx.stroke();
      ctx.rotate((Math.PI * 2) / count);
    }
  }
  ctx.restore();
}

/**
 * Paint the chamfered astrological background frame for the relic lore card.
 */
export function drawItemFrame(ctx, tint) {
  const w = CARD_WIDTH;
  const h = CARD_HEIGHT;
  ctx.save();
  chamferRectPath(ctx, 3, 3, w - 6, h - 6, 16);
  ctx.clip();
  const night = ctx.createLinearGradient(0, 0, 0, h);
  night.addColorStop(0, "#1c294cf7");
  night.addColorStop(0.42, "#0b122cf5");
  night.addColorStop(1, "#0e102bef");
  ctx.fillStyle = night;
  ctx.fillRect(0, 0, w, h);
  const halo = ctx.createRadialGradient(44, 41, 5, 44, 41, 151);
  halo.addColorStop(0, tint + "48");
  halo.addColorStop(1, tint + "00");
  ctx.fillStyle = halo;
  ctx.fillRect(0, 0, w, h);
  // Fine orbit lines and a fixed star field keep the header still on redraw.
  ctx.strokeStyle = tint + "35";
  ctx.lineWidth = 0.65;
  for (const radius of [59, 68]) {
    ctx.beginPath();
    ctx.ellipse(w - 18, -8, 124, radius, -0.5, 0, Math.PI * 2);
    ctx.stroke();
  }
  for (let i = 0; i < 27; i++) {
    ctx.fillStyle = i % 4 ? "#e5f7ff66" : tint;
    drawFourPointStar(ctx, w - 10 - ((i * 43) % 121), 9 + ((i * 17) % 63), i % 8 ? 0.85 : 3.1, 0.52);
    ctx.fill();
  }
  ctx.fillStyle = tint + "0c";
  ctx.fillRect(0, FLAVOR_TOP, w, h - FLAVOR_TOP);
  ctx.restore();

  const edge = ctx.createLinearGradient(0, 0, w, h);
  edge.addColorStop(0, "#ffdf9a");
  edge.addColorStop(0.33, tint + "ba");
  edge.addColorStop(0.7, "#8998c082");
  edge.addColorStop(1, "#ffe4a3");
  chamferRectPath(ctx, 3, 3, w - 6, h - 6, 16);
  ctx.strokeStyle = edge;
  ctx.lineWidth = 1.1;
  ctx.stroke();
  ctx.strokeStyle = "#ffe6b4";
  ctx.lineWidth = 2;
  ctx.beginPath();
  ctx.moveTo(3, 29);
  ctx.lineTo(3, 19);
  ctx.lineTo(19, 3);
  ctx.lineTo(56, 3);
  ctx.moveTo(w - 56, h - 3);
  ctx.lineTo(w - 19, h - 3);
  ctx.lineTo(w - 3, h - 19);
  ctx.lineTo(w - 3, h - 29);
  ctx.stroke();
  for (const y of [81, FLAVOR_TOP]) {
    const line = ctx.createLinearGradient(21, 0, w - 21, 0);
    line.addColorStop(0, tint + "b0");
    line.addColorStop(1, tint + "21");
    ctx.fillStyle = line;
    ctx.fillRect(21, y, w - 42, 0.75);
    drawDiamond(ctx, 21, y, 2.5);
    ctx.fill();
  }
}

/**
 * Generate procedural particle sprite maps (`heart`, `flame`, `vapor`, `mist`, `frost`, `star`).
 */
export function makeParticleSpriteTexture(kind) {
  const c = document.createElement("canvas");
  c.width = 128;
  c.height = 128;
  const ctx = c.getContext("2d");
  ctx.translate(64, 64);
  if (kind === "heart") {
    const grad = ctx.createRadialGradient(0, -4, 4, 0, 0, 48);
    grad.addColorStop(0, "#ffd6ec");
    grad.addColorStop(1, "#ff66b2");
    ctx.fillStyle = grad;
    ctx.shadowColor = "rgba(255, 110, 185, 0.7)";
    ctx.shadowBlur = 14;
    ctx.beginPath();
    ctx.moveTo(0, 28);
    ctx.bezierCurveTo(-40, 2, -40, -32, -16, -32);
    ctx.bezierCurveTo(-4, -32, 0, -18, 0, -14);
    ctx.bezierCurveTo(0, -18, 4, -32, 16, -32);
    ctx.bezierCurveTo(40, -32, 40, 2, 0, 28);
    ctx.closePath();
    ctx.fill();
  } else if (kind === "flame") {
    const grad = ctx.createRadialGradient(0, 4, 2, 0, 0, 56);
    grad.addColorStop(0, "rgba(255, 255, 235, 1)");
    grad.addColorStop(0.28, "rgba(254, 215, 102, 0.96)");
    grad.addColorStop(0.62, "rgba(249, 115, 22, 0.68)");
    grad.addColorStop(1, "rgba(220, 38, 38, 0)");
    ctx.fillStyle = grad;
    ctx.beginPath();
    ctx.arc(0, 0, 56, 0, Math.PI * 2);
    ctx.fill();
  } else if (kind === "vapor") {
    // Layer off-center wisps once. Rotating this map per mote avoids a
    // procession of identical discs without running a noise shader per sprite.
    for (let i = 0; i < 80; i++) {
      const a = i * 2.4;
      const r = 32 * Math.sqrt(i / 80);
      const x = r * Math.cos(a);
      const y = r * Math.sin(a);
      const radius = 30 - r * 0.55 + 4 * Math.cos(13 * a);
      const grad = ctx.createRadialGradient(x, y, 0, x, y, radius);
      grad.addColorStop(0, "rgba(255,255,255,0.3)");
      grad.addColorStop(0.47, "rgba(255,255,255,0.08)");
      grad.addColorStop(1, "rgba(255,255,255,0)");
      ctx.fillStyle = grad;
      ctx.fillRect(x - radius, y - radius, 2 * radius, 2 * radius);
    }
  } else if (kind === "mist") {
    const grad = ctx.createRadialGradient(0, 0, 1, 0, 0, 60);
    grad.addColorStop(0, "rgba(255, 255, 255, 1)");
    grad.addColorStop(0.32, "rgba(255, 255, 255, 0.58)");
    grad.addColorStop(0.68, "rgba(255, 255, 255, 0.18)");
    grad.addColorStop(1, "rgba(255, 255, 255, 0)");
    ctx.fillStyle = grad;
    ctx.beginPath();
    ctx.arc(0, 0, 60, 0, Math.PI * 2);
    ctx.fill();
  } else if (kind === "frost") {
    const grad = ctx.createRadialGradient(0, 0, 1, 0, 0, 46);
    grad.addColorStop(0, "rgba(255, 255, 255, 1)");
    grad.addColorStop(0.32, "rgba(125, 211, 252, 0.92)");
    grad.addColorStop(0.7, "rgba(56, 189, 248, 0.35)");
    grad.addColorStop(1, "rgba(56, 189, 248, 0)");
    ctx.fillStyle = grad;
    ctx.beginPath();
    ctx.moveTo(0, -52);
    ctx.quadraticCurveTo(6, -6, 52, 0);
    ctx.quadraticCurveTo(6, 6, 0, 52);
    ctx.quadraticCurveTo(-6, 6, -52, 0);
    ctx.quadraticCurveTo(-6, -6, 0, -52);
    ctx.closePath();
    ctx.fill();
  } else {
    const grad = ctx.createRadialGradient(0, 0, 2, 0, 0, 48);
    grad.addColorStop(0, "#ffffff");
    grad.addColorStop(0.4, "#8be9ff");
    grad.addColorStop(1, "rgba(103, 232, 249, 0)");
    ctx.fillStyle = grad;
    ctx.beginPath();
    ctx.moveTo(0, -46);
    ctx.quadraticCurveTo(6, -6, 46, 0);
    ctx.quadraticCurveTo(6, 6, 0, 46);
    ctx.quadraticCurveTo(-6, 6, -46, 0);
    ctx.quadraticCurveTo(-6, -6, 0, -46);
    ctx.closePath();
    ctx.fill();
  }
  const tex = new THREE.CanvasTexture(c);
  tex.colorSpace = THREE.SRGBColorSpace;
  return tex;
}

/**
 * Generate the glowing frost rune circle texture used by spell casting seals.
 */
export function makeRuneCircleTexture() {
  const c = document.createElement("canvas");
  c.width = 256;
  c.height = 256;
  const ctx = c.getContext("2d");
  ctx.translate(128, 128);

  const glow = ctx.createRadialGradient(0, 0, 12, 0, 0, 120);
  glow.addColorStop(0, "rgba(165, 243, 252, 0.55)");
  glow.addColorStop(0.55, "rgba(56, 189, 248, 0.24)");
  glow.addColorStop(1, "rgba(56, 189, 248, 0)");
  ctx.fillStyle = glow;
  ctx.beginPath();
  ctx.arc(0, 0, 120, 0, Math.PI * 2);
  ctx.fill();

  ctx.strokeStyle = "rgba(165, 243, 252, 0.95)";
  ctx.shadowColor = "rgba(56, 189, 248, 0.95)";
  ctx.shadowBlur = 12;
  ctx.lineWidth = 3;
  ctx.beginPath();
  ctx.arc(0, 0, 96, 0, Math.PI * 2);
  ctx.stroke();

  ctx.lineWidth = 1.8;
  ctx.beginPath();
  ctx.arc(0, 0, 74, 0, Math.PI * 2);
  ctx.stroke();

  for (let pass = 0; pass < 2; pass++) {
    ctx.save();
    ctx.rotate(pass * (Math.PI / 3));
    ctx.beginPath();
    for (let i = 0; i < 3; i++) {
      const a = (i * Math.PI * 2) / 3 - Math.PI / 2;
      const x = Math.cos(a) * 74;
      const y = Math.sin(a) * 74;
      if (i === 0) ctx.moveTo(x, y);
      else ctx.lineTo(x, y);
    }
    ctx.closePath();
    ctx.stroke();
    ctx.restore();
  }

  for (let i = 0; i < 12; i++) {
    const a = (i * Math.PI * 2) / 12;
    ctx.beginPath();
    ctx.moveTo(Math.cos(a) * 78, Math.sin(a) * 78);
    ctx.lineTo(Math.cos(a) * 92, Math.sin(a) * 92);
    ctx.stroke();
  }

  const tex = new THREE.CanvasTexture(c);
  tex.colorSpace = THREE.SRGBColorSpace;
  return tex;
}

function _roundRectPath(ctx, x, y, w, h, r) {
  const rr = Math.min(r, w / 2, h / 2);
  ctx.beginPath();
  ctx.moveTo(x + rr, y);
  ctx.arcTo(x + w, y, x + w, y + h, rr);
  ctx.arcTo(x + w, y + h, x, y + h, rr);
  ctx.arcTo(x, y + h, x, y, rr);
  ctx.arcTo(x, y, x + w, y, rr);
  ctx.closePath();
}

function _createRoundedBoxShape(w, h, r) {
  const hw = w / 2;
  const hh = h / 2;
  const rr = Math.min(r, hw, hh);
  const s = new THREE.Shape();
  s.moveTo(-hw + rr, -hh);
  s.lineTo(hw - rr, -hh);
  s.absarc(hw - rr, -hh + rr, rr, -Math.PI / 2, 0, false);
  s.lineTo(hw, hh - rr);
  s.absarc(hw - rr, hh - rr, rr, 0, Math.PI / 2, false);
  s.lineTo(-hw + rr, hh);
  s.absarc(-hw + rr, hh - rr, rr, Math.PI / 2, Math.PI, false);
  s.lineTo(-hw, -hh + rr);
  s.absarc(-hw + rr, -hh + rr, rr, Math.PI, Math.PI * 1.5, false);
  return s;
}

function _drawNanikaRibbonN(ctx, cx, cy, size) {
  const sc = size / 432;
  ctx.save();
  ctx.translate(cx, cy);
  ctx.scale(sc, sc);
  ctx.translate(-512, -512);

  ctx.shadowColor = "rgba(3, 7, 18, 0.72)";
  ctx.shadowBlur = 18;
  ctx.shadowOffsetY = 12;

  const pillarGrad = ctx.createLinearGradient(0, 296, 0, 728);
  pillarGrad.addColorStop(0, "#eef5ff");
  pillarGrad.addColorStop(0.55, "#c7d6ec");
  pillarGrad.addColorStop(1, "#9eb2ce");

  const pillarStroke = ctx.createLinearGradient(0, 296, 0, 560);
  pillarStroke.addColorStop(0, "rgba(255, 255, 255, 0.85)");
  pillarStroke.addColorStop(1, "rgba(255, 255, 255, 0.08)");

  for (const px of [312, 620]) {
    _roundRectPath(ctx, px, 296, 92, 432, 18);
    ctx.fillStyle = pillarGrad;
    ctx.fill();
    ctx.save();
    ctx.shadowColor = "transparent";
    ctx.lineWidth = 4;
    ctx.strokeStyle = pillarStroke;
    ctx.stroke();
    ctx.restore();
  }

  const ribbonPath = new Path2D(
    "M 330 296 H 388 C 399 296 408 301 414 310 L 708 700 C 715 710 710 728 694 728 H 636 C 625 728 616 723 610 714 L 316 324 C 309 314 314 296 330 296 Z"
  );
  const ribGrad = ctx.createLinearGradient(340, 296, 680, 728);
  ribGrad.addColorStop(0, "#ffffff");
  ribGrad.addColorStop(0.52, "#f4f8ff");
  ribGrad.addColorStop(1, "#fde68a");
  ctx.shadowColor = "rgba(8, 12, 32, 0.68)";
  ctx.shadowBlur = 22;
  ctx.shadowOffsetY = 14;
  ctx.fillStyle = ribGrad;
  ctx.fill(ribbonPath);

  ctx.shadowColor = "transparent";
  ctx.lineWidth = 5;
  ctx.strokeStyle = "rgba(255, 255, 255, 0.85)";
  ctx.stroke(ribbonPath);
  ctx.restore();
}
