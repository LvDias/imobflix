import createClient from "openapi-fetch";
import type { components, paths } from "./schema";

type ErrorBody = components["schemas"]["ErrorBody"];

export class ApiError extends Error {
  readonly status: number;
  readonly retryAfter: number | undefined;
  readonly detail: ErrorBody["error"] | undefined;

  constructor(response: Response, body?: ErrorBody) {
    super(`API responded ${response.status}`);
    this.status = response.status;
    this.retryAfter = Number(response.headers.get("Retry-After")) || undefined;
    this.detail = body?.error;
  }
}

const sessionLock = "session";
const refreshedAtKey = "session-refreshed-at";
const accessRoutes = /^\/api\/sign-(in|out|ups)(\/|$)/;

async function refreshSession(url: string, refreshedAt: string | null) {
  if (localStorage.getItem(refreshedAtKey) !== refreshedAt) return true;
  const response = await globalThis.fetch(new URL("/api/sessions/refresh", url), { method: "POST", keepalive: true });
  if (response.status === 401) return false;
  if (!response.ok) throw new Error(`Session refresh responded ${response.status}`);
  localStorage.setItem(refreshedAtKey, String(Date.now()));
  return true;
}

async function send(request: Request) {
  if (accessRoutes.test(new URL(request.url).pathname)) {
    return navigator.locks.request(sessionLock, () => globalThis.fetch(request));
  }
  const refreshedAt = localStorage.getItem(refreshedAtKey);
  const response = await globalThis.fetch(request.clone());
  if (response.status !== 401) return response;
  const refreshed = await navigator.locks.request(sessionLock, () => refreshSession(request.url, refreshedAt));
  return refreshed ? globalThis.fetch(request) : response;
}

export const api = createClient<paths>({
  baseUrl: typeof window === "undefined" ? undefined : window.location.origin,
  fetch: send,
});
