import type { CellBounds } from "../engine/protocol.js";

const MIN_ZOOM = 0.08;
const MAX_ZOOM = 96;

export interface CameraSnapshot {
  anchorX: bigint;
  anchorY: bigint;
  offsetX: number;
  offsetY: number;
  zoom: number;
}

export class Camera {
  anchorX = 0n;
  anchorY = 0n;
  offsetX = 0;
  offsetY = 0;
  zoom = 14;

  restore(snapshot: CameraSnapshot): void {
    this.anchorX = snapshot.anchorX;
    this.anchorY = snapshot.anchorY;
    this.offsetX = finite(snapshot.offsetX, 0);
    this.offsetY = finite(snapshot.offsetY, 0);
    this.zoom = clamp(finite(snapshot.zoom, 14), MIN_ZOOM, MAX_ZOOM);
    this.#normalize();
  }

  snapshot(): CameraSnapshot {
    return {
      anchorX: this.anchorX,
      anchorY: this.anchorY,
      offsetX: this.offsetX,
      offsetY: this.offsetY,
      zoom: this.zoom,
    };
  }

  panByPixels(deltaX: number, deltaY: number): void {
    this.offsetX -= deltaX / this.zoom;
    this.offsetY -= deltaY / this.zoom;
    this.#normalize();
  }

  zoomAt(screenX: number, screenY: number, factor: number, width: number, height: number): void {
    const beforeX = (screenX - width / 2) / this.zoom + this.offsetX;
    const beforeY = (screenY - height / 2) / this.zoom + this.offsetY;
    this.zoom = clamp(this.zoom * factor, MIN_ZOOM, MAX_ZOOM);
    this.offsetX = beforeX - (screenX - width / 2) / this.zoom;
    this.offsetY = beforeY - (screenY - height / 2) / this.zoom;
    this.#normalize();
  }

  screenToCell(screenX: number, screenY: number, width: number, height: number): [bigint, bigint] {
    const localX = Math.floor((screenX - width / 2) / this.zoom + this.offsetX);
    const localY = Math.floor((screenY - height / 2) / this.zoom + this.offsetY);
    return [this.anchorX + BigInt(localX), this.anchorY + BigInt(localY)];
  }

  cellToScreen(x: bigint, y: bigint, width: number, height: number): [number, number] {
    return [
      width / 2 + (Number(x - this.anchorX) - this.offsetX) * this.zoom,
      height / 2 + (Number(y - this.anchorY) - this.offsetY) * this.zoom,
    ];
  }

  visibleBounds(width: number, height: number, marginCells = 2): CellBounds {
    const halfWidth = width / (2 * this.zoom) + marginCells;
    const halfHeight = height / (2 * this.zoom) + marginCells;
    return {
      minX: this.anchorX + BigInt(Math.floor(this.offsetX - halfWidth)),
      minY: this.anchorY + BigInt(Math.floor(this.offsetY - halfHeight)),
      maxX: this.anchorX + BigInt(Math.ceil(this.offsetX + halfWidth)),
      maxY: this.anchorY + BigInt(Math.ceil(this.offsetY + halfHeight)),
    };
  }

  frame(cells: BigInt64Array, width: number, height: number): void {
    if (cells.length < 2) {
      this.anchorX = 0n;
      this.anchorY = 0n;
      this.offsetX = 0;
      this.offsetY = 0;
      this.zoom = 14;
      return;
    }
    let minX = cells[0] ?? 0n;
    let maxX = minX;
    let minY = cells[1] ?? 0n;
    let maxY = minY;
    for (let index = 2; index < cells.length; index += 2) {
      const x = cells[index] ?? 0n;
      const y = cells[index + 1] ?? 0n;
      minX = x < minX ? x : minX;
      maxX = x > maxX ? x : maxX;
      minY = y < minY ? y : minY;
      maxY = y > maxY ? y : maxY;
    }
    this.anchorX = minX + (maxX - minX) / 2n;
    this.anchorY = minY + (maxY - minY) / 2n;
    this.offsetX = Number((minX + maxX) % 2n) / 2;
    this.offsetY = Number((minY + maxY) % 2n) / 2;
    const worldWidth = Number(maxX - minX + 1n);
    const worldHeight = Number(maxY - minY + 1n);
    this.zoom = clamp(Math.min(width / (worldWidth + 8), height / (worldHeight + 8)), MIN_ZOOM, 28);
  }

  #normalize(): void {
    const shiftX = Math.trunc(this.offsetX);
    const shiftY = Math.trunc(this.offsetY);
    this.anchorX += BigInt(shiftX);
    this.anchorY += BigInt(shiftY);
    this.offsetX -= shiftX;
    this.offsetY -= shiftY;
  }
}

function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value));
}

function finite(value: number, fallback: number): number {
  return Number.isFinite(value) ? value : fallback;
}
