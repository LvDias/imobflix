import type { components } from "./schema";

type Transport = (request: Request) => Promise<Response>;

const sessionLock = "session";
const refreshedAtKey = "session-refreshed-at";
const signUpRoutes = /^\/api\/sign-ups(\/|$)/;
const sessionRoutes = /^\/api\/(sign-(in|out)(\/|$)|sign-ups\/current\/[^/]+\/confirm$)/;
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
  if (!signUpRoutes.test(pathname)) return true;
  const body: components["schemas"]["SignUpResponse"] = await response.clone().json();
  return body.data.completed;
}

async function changeSession(request: Request) {
  const response = await navigator.locks.request(sessionLock, () =>
    globalThis.fetch(request, { signal: AbortSignal.timeout(15_000) }),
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

async function writeAsPagePerson(request: Request, transport: Transport) {
  if (!pagePerson) return transport(request);
  const { response } = await navigator.locks.request(sessionLock, { mode: "shared" }, async () => {
    const current = await globalThis.fetch(new URL("/api/me", request.url), { signal: AbortSignal.timeout(10_000) });
    if (current.status === 401) return { response: Promise.resolve(current) };
    if (!current.ok) throw new Error(`Session check responded ${current.status}`);
    confirmPerson((await current.json()).data);
    const response = transport(request);
    await Promise.race([response.catch(() => {}), new Promise((resolve) => setTimeout(resolve, 5_000))]);
    return { response };
  });
  return response;
}

async function uploadWithProgress(request: Request, onProgress: (fraction: number) => void) {
  const body = await request.arrayBuffer();
  request.signal.throwIfAborted();
  return new Promise<Response>((resolve, reject) => {
    const upload = new XMLHttpRequest();
    upload.open(request.method, request.url);
    request.headers.forEach((value, name) => upload.setRequestHeader(name, value));
    upload.upload.onprogress = (event) => onProgress(event.loaded / event.total);
    upload.onload = () =>
      resolve(
        new Response(upload.responseText || null, {
          status: upload.status,
          headers: { "Retry-After": upload.getResponseHeader("Retry-After") ?? "" },
        }),
      );
    upload.onerror = () => reject(new TypeError("Upload failed"));
    upload.onabort = () => reject(request.signal.reason);
    request.signal.addEventListener("abort", () => upload.abort());
    upload.send(body);
  });
}

export function sendWithProgress(onProgress: (fraction: number) => void) {
  return (request: Request) => sendThrough(request, (attempt) => uploadWithProgress(attempt, onProgress));
}

export function send(request: Request) {
  return sendThrough(request, globalThis.fetch);
}

async function sendThrough(request: Request, transport: Transport) {
  const { pathname } = new URL(request.url);
  if (sessionRoutes.test(pathname)) return changeSession(request);
  if (signUpRoutes.test(pathname)) return globalThis.fetch(request, { signal: AbortSignal.timeout(60_000) });
  const attempt = (copy: Request) =>
    request.method === "GET" ? transport(copy) : writeAsPagePerson(copy, transport);
  const refreshedAt = localStorage.getItem(refreshedAtKey);
  const response = await attempt(request.clone());
  if (response.status !== 401) return response;
  const refreshed = await navigator.locks.request(sessionLock, () => refreshSession(request.url, refreshedAt));
  return refreshed ? attempt(request) : response;
}
