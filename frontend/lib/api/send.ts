import type { components } from "./schema";

const sessionLock = "session";
const refreshedAtKey = "session-refreshed-at";
const accessRoutes = /^\/api\/sign-(in|out|ups)(\/|$)/;
const channel = typeof window === "undefined" ? undefined : new BroadcastChannel("session");

let pagePerson: string | undefined;
let leavePage = () => {};

export function onPersonChange(leave: () => void) {
  const listener = () => {
    if (pagePerson) leave();
  };
  leavePage = leave;
  channel?.addEventListener("message", listener);
  return () => channel?.removeEventListener("message", listener);
}

export function confirmPerson(user: components["schemas"]["CurrentUserDto"]) {
  const person = `${user.id} ${user.workspace?.id}`;
  pagePerson ??= person;
  if (person === pagePerson) return;
  leavePage();
  throw new Error("Another person signed in on this browser");
}

async function changedSession(request: Request, response: Response) {
  if (!response.ok || request.method === "GET") return false;
  const { pathname } = new URL(request.url);
  if (!pathname.startsWith("/api/sign-ups")) return true;
  if (!pathname.endsWith("/confirm")) return false;
  const body: components["schemas"]["SignUpResponse"] = await response.clone().json();
  return body.data.completed;
}

async function changeSession(request: Request, limit: number) {
  const response = await navigator.locks.request(sessionLock, () =>
    globalThis.fetch(request, { signal: AbortSignal.timeout(limit) }),
  );
  if (await changedSession(request, response)) channel?.postMessage("changed");
  return response;
}

async function refreshSession(url: string, refreshedAt: string | null) {
  if (localStorage.getItem(refreshedAtKey) !== refreshedAt) return true;
  const response = await globalThis.fetch(new URL("/api/sessions/refresh", url), {
    method: "POST",
    keepalive: true,
    signal: AbortSignal.timeout(10_000),
  });
  if (response.status === 401) return false;
  if (!response.ok) throw new Error(`Session refresh responded ${response.status}`);
  localStorage.setItem(refreshedAtKey, String(Date.now()));
  return true;
}

async function writeAsPagePerson(request: Request) {
  if (!pagePerson) return globalThis.fetch(request);
  const { response } = await navigator.locks.request(sessionLock, { mode: "shared" }, async () => {
    const current = await globalThis.fetch(new URL("/api/me", request.url), { signal: AbortSignal.timeout(10_000) });
    if (current.status === 401) return { response: Promise.resolve(current) };
    if (!current.ok) throw new Error(`Session check responded ${current.status}`);
    confirmPerson((await current.json()).data);
    const response = globalThis.fetch(request);
    await Promise.race([response.catch(() => {}), new Promise((resolve) => setTimeout(resolve, 5_000))]);
    return { response };
  });
  return response;
}

export async function send(request: Request) {
  const access = accessRoutes.exec(new URL(request.url).pathname);
  if (access) return changeSession(request, access[1] === "ups" ? 60_000 : 15_000);
  const attempt = request.method === "GET" ? globalThis.fetch : writeAsPagePerson;
  const refreshedAt = localStorage.getItem(refreshedAtKey);
  const response = await attempt(request.clone());
  if (response.status !== 401) return response;
  const refreshed = await navigator.locks.request(sessionLock, () => refreshSession(request.url, refreshedAt));
  return refreshed ? attempt(request) : response;
}
