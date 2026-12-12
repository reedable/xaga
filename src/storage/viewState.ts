import { isCaptureMode } from "../platform/captureMode";

const captureViewState = new Map<string, unknown>();

// Client-side view state (not user settings): transient UI state that belongs to the
// UI layer, persisted in the browser via IndexedDB. A minimal keyed store — one object
// store of arbitrary values — so view state can be added without a backend round-trip.

const DB_NAME = "xaga";
const DB_VERSION = 1;
const STORE = "view-state";

function openDb(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const request = indexedDB.open(DB_NAME, DB_VERSION);
    request.onupgradeneeded = () => {
      if (!request.result.objectStoreNames.contains(STORE)) {
        request.result.createObjectStore(STORE);
      }
    };
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });
}

export async function getViewState<T>(key: string): Promise<T | undefined> {
  if (isCaptureMode)
    return structuredClone(captureViewState.get(key)) as T | undefined;
  const db = await openDb();
  try {
    return await new Promise<T | undefined>((resolve, reject) => {
      const request = db
        .transaction(STORE, "readonly")
        .objectStore(STORE)
        .get(key);
      request.onsuccess = () => resolve(request.result as T | undefined);
      request.onerror = () => reject(request.error);
    });
  } finally {
    db.close();
  }
}

export async function setViewState<T>(key: string, value: T): Promise<void> {
  if (isCaptureMode) {
    captureViewState.set(key, structuredClone(value));
    return;
  }
  const db = await openDb();
  try {
    await new Promise<void>((resolve, reject) => {
      const tx = db.transaction(STORE, "readwrite");
      tx.objectStore(STORE).put(value, key);
      tx.oncomplete = () => resolve();
      tx.onerror = () => reject(tx.error);
    });
  } finally {
    db.close();
  }
}

export async function deleteViewState(key: string): Promise<void> {
  if (isCaptureMode) {
    captureViewState.delete(key);
    return;
  }
  const db = await openDb();
  try {
    await new Promise<void>((resolve, reject) => {
      const tx = db.transaction(STORE, "readwrite");
      tx.objectStore(STORE).delete(key);
      tx.oncomplete = () => resolve();
      tx.onerror = () => reject(tx.error);
    });
  } finally {
    db.close();
  }
}
