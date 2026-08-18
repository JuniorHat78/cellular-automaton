/// <reference lib="webworker" />

import init, { StudioEngine } from "../wasm/life_wasm.js";

interface JumpRequest {
  wasmUrl: string;
  generation: bigint;
  generations: bigint;
  cells: BigInt64Array;
}

interface JumpResponse {
  ok: true;
  generation: bigint;
  cells: BigInt64Array;
}

interface JumpFailure {
  ok: false;
  message: string;
}

const scope = self as DedicatedWorkerGlobalScope;

scope.onmessage = (event: MessageEvent<JumpRequest>) => {
  void runJump(event.data);
};

async function runJump(request: JumpRequest): Promise<void> {
  try {
    await init({ module_or_path: request.wasmUrl });
    const engine = StudioEngine.blank();
    engine.loadCells(request.generation, request.cells);
    engine.advance(request.generations);
    const cells = engine.liveCells();
    const response: JumpResponse = {
      ok: true,
      generation: engine.generation(),
      cells,
    };
    engine.free();
    scope.postMessage(response, [cells.buffer]);
  } catch (error) {
    const response: JumpFailure = { ok: false, message: errorMessage(error) };
    scope.postMessage(response);
  }
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}
