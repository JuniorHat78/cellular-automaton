import type { HistoryBudgetMiB } from "../engine/protocol.js";
import type { CameraSnapshot } from "../render/camera.js";
import type { VisualSettings } from "../render/renderer.js";

const DATABASE_NAME = "life-studio";
const STORE_NAME = "documents";
const ACTIVE_KEY = "active";

export interface StudioDocumentV1 {
  schemaVersion: 1;
  savedAt: number;
  worldName?: string;
  generation: bigint;
  seed: BigInt64Array;
  cells: BigInt64Array;
  camera: CameraSnapshot;
  visuals: VisualSettings;
  historyBudgetMiB: HistoryBudgetMiB;
  playbackRate: number | "max";
  randomSeed: bigint;
}

export async function loadDocument(): Promise<StudioDocumentV1 | undefined> {
  const database = await openDatabase();
  try {
    const value = await request<unknown>(database.transaction(STORE_NAME).objectStore(STORE_NAME).get(ACTIVE_KEY));
    return validateDocument(value);
  } finally {
    database.close();
  }
}

export async function saveDocument(document: StudioDocumentV1): Promise<void> {
  validateDocument(document);
  const database = await openDatabase();
  try {
    const transaction = database.transaction(STORE_NAME, "readwrite");
    transaction.objectStore(STORE_NAME).put(document, ACTIVE_KEY);
    await transactionDone(transaction);
  } finally {
    database.close();
  }
}

function openDatabase(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const opening = indexedDB.open(DATABASE_NAME, 1);
    opening.onupgradeneeded = () => {
      const database = opening.result;
      if (!database.objectStoreNames.contains(STORE_NAME)) database.createObjectStore(STORE_NAME);
    };
    opening.onsuccess = () => resolve(opening.result);
    opening.onerror = () => reject(opening.error ?? new Error("IndexedDB failed to open"));
    opening.onblocked = () => reject(new Error("IndexedDB upgrade was blocked by another tab"));
  });
}

function request<T>(operation: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    operation.onsuccess = () => resolve(operation.result);
    operation.onerror = () => reject(operation.error ?? new Error("IndexedDB request failed"));
  });
}

function transactionDone(transaction: IDBTransaction): Promise<void> {
  return new Promise((resolve, reject) => {
    transaction.oncomplete = () => resolve();
    transaction.onerror = () => reject(transaction.error ?? new Error("IndexedDB transaction failed"));
    transaction.onabort = () => reject(transaction.error ?? new Error("IndexedDB transaction aborted"));
  });
}

function validateDocument(value: unknown): StudioDocumentV1 | undefined {
  if (value === undefined) return undefined;
  if (typeof value !== "object" || value === null) throw new Error("The saved studio document is corrupt.");
  const document = value as Partial<StudioDocumentV1>;
  if (
    document.schemaVersion !== 1 ||
    typeof document.generation !== "bigint" ||
    !(document.seed instanceof BigInt64Array) ||
    !(document.cells instanceof BigInt64Array) ||
    document.seed.length % 2 !== 0 ||
    document.cells.length % 2 !== 0 ||
    (document.worldName !== undefined && typeof document.worldName !== "string") ||
    typeof document.camera !== "object" ||
    typeof document.visuals !== "object"
  ) {
    throw new Error("The saved studio document has an unsupported or invalid schema.");
  }
  return document as StudioDocumentV1;
}
