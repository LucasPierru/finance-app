import { writable } from "svelte/store";

export type Notice = {
  id: number;
  message: string;
  kind: "error" | "success";
};

const DISMISS_AFTER_MS = 8000;
const MAX_VISIBLE = 3;
let nextId = 1;

/** Messages shown at the bottom of the screen by `Notices.svelte`. */
export const notices = writable<Notice[]>([]);

export function dismissNotice(id: number): void {
  notices.update((list) => list.filter((notice) => notice.id !== id));
}

/** Shows a short message to the user; it disappears by itself after a few seconds. */
export function notify(message: string, kind: Notice["kind"] = "error"): void {
  const id = nextId++;
  notices.update((list) => [...list.slice(-(MAX_VISIBLE - 1)), { id, message, kind }]);
  setTimeout(() => dismissNotice(id), DISMISS_AFTER_MS);
}

/** The message of an error thrown by the API client, or a fallback. */
export function errorMessage(error: unknown, fallback = "Something went wrong"): string {
  return error instanceof Error && error.message ? error.message : fallback;
}
