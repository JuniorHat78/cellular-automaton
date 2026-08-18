import assert from "node:assert/strict";
import { describe, it } from "node:test";

import { Camera } from "../src/render/camera.js";

describe("Camera", () => {
  it("keeps cell picking precise beyond JavaScript's safe integer range", () => {
    const camera = new Camera();
    camera.restore({ anchorX: 1n << 60n, anchorY: -(1n << 60n), offsetX: 0, offsetY: 0, zoom: 16 });

    assert.deepEqual(camera.screenToCell(400, 300, 800, 600), [1n << 60n, -(1n << 60n)]);
    assert.deepEqual(camera.screenToCell(416, 316, 800, 600), [(1n << 60n) + 1n, -(1n << 60n) + 1n]);
  });

  it("zooms around the pointer without moving the world beneath it", () => {
    const camera = new Camera();
    const before = camera.screenToCell(613, 217, 800, 600);
    camera.zoomAt(613, 217, 2, 800, 600);
    const after = camera.screenToCell(613, 217, 800, 600);
    assert.deepEqual(after, before);
  });

  it("frames a world using a BigInt anchor", () => {
    const camera = new Camera();
    const origin = 1n << 58n;
    camera.frame(BigInt64Array.from([origin, origin, origin + 100n, origin + 50n]), 1000, 600);
    assert.equal(camera.anchorX, origin + 50n);
    assert.equal(camera.anchorY, origin + 25n);
    assert.ok(camera.zoom > 0);
  });
});
