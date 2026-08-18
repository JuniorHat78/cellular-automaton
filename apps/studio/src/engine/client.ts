import {
  PROTOCOL_VERSION,
  isWorkerEvent,
  makeEnvelope,
  transferablesForCommand,
  type HistoryBudgetMiB,
  type WorkerCommand,
  type WorkerEvent,
} from "./protocol.js";

type CommandBody = WorkerCommand extends infer Command
  ? Command extends WorkerCommand
    ? Omit<Command, "protocol" | "sessionId" | "requestId">
    : never
  : never;

export class EngineClient extends EventTarget {
  #worker: Worker;
  #sessionId = crypto.randomUUID();
  #requestId = 0;
  #ready: Promise<void>;
  #resolveReady: (() => void) | undefined;

  constructor(historyBudgetMiB: HistoryBudgetMiB) {
    super();
    this.#worker = this.#createWorker();
    this.#ready = new Promise((resolve) => {
      this.#resolveReady = resolve;
    });
    this.send({
      type: "initialize",
      wasmUrl: new URL("../wasm/life_wasm_bg.wasm", import.meta.url).href,
      historyBudgetMiB,
    });
  }

  ready(): Promise<void> {
    return this.#ready;
  }

  send(body: CommandBody): number {
    const requestId = ++this.#requestId;
    const command = { ...makeEnvelope(this.#sessionId, requestId), ...body } as WorkerCommand;
    this.#worker.postMessage(command, transferablesForCommand(command));
    return requestId;
  }

  destroy(): void {
    this.#worker.terminate();
  }

  #createWorker(): Worker {
    const worker = new Worker(new URL("./worker.js", import.meta.url), {
      name: "life-simulation",
      type: "module",
    });
    worker.onmessage = (event: MessageEvent<unknown>) => {
      if (!isWorkerEvent(event.data) || event.data.sessionId !== this.#sessionId) return;
      if (event.data.type === "ready") {
        this.#resolveReady?.();
        this.#resolveReady = undefined;
      }
      this.dispatchEvent(new CustomEvent<WorkerEvent>("event", { detail: event.data }));
    };
    worker.onerror = (event) => {
      const detail: WorkerEvent = {
        protocol: PROTOCOL_VERSION,
        sessionId: this.#sessionId,
        requestId: this.#requestId,
        type: "error",
        code: "worker-crashed",
        message: event.message || "The simulation worker stopped unexpectedly.",
        recoverable: false,
      };
      this.dispatchEvent(new CustomEvent<WorkerEvent>("event", { detail }));
    };
    return worker;
  }
}

export function workerEvent(event: Event): WorkerEvent {
  return (event as CustomEvent<WorkerEvent>).detail;
}
