import { openChannel } from "@/lib/open-channel";
import type { components } from "./schema";

type Transport = (request: Request) => Promise<Response>;

const sessionLock = "session";
const refreshedAtKey = "session-refreshed-at";
const signUpRoutes = /^\/api\/sign-ups(\/|$)/;
const switchRoute = "/api/active-workspace";
const sessionRoutes = /^\/api\/(active-workspace$|sign-(in|out)(\/|$)|sign-ups\/current\/[^/]+\/confirm$)/;
const accountNotice = "account";
const channel = openChannel("session");

type Leaving = { path?: string; notice?: string | { warning: string }; signedOut?: boolean; saysLoss?: boolean; lostAccount?: { personId: string; name?: string; choosing: boolean } };
type PageWatch = { leave: (leaving: Leaving) => void; stop: (accountName?: string) => void; recheck: () => void };

export class AccountChangedError extends Error {}
// A reading refused until the person accepts the new terms. Not an ApiError: the pages take its 403 for a lost permission,
// and would drop what is on the screen with what was typed in it.
export class TermsOutdatedError extends Error {}

const stopped = new AbortController();
let page: { personId: string; account?: { id: string; name?: string }; suspended?: boolean; isToLeave?: boolean } | undefined;
let watch: PageWatch = { leave: () => {}, stop: () => {}, recheck: () => {} };

export function watchPage(next: PageWatch) {
  const listener = ({ data }: MessageEvent) => {
    if (!page) return;
    if (data === accountNotice) void checkPage();
    else next.leave({});
  };
  watch = next;
  channel?.addEventListener("message", listener);
  return () => channel?.removeEventListener("message", listener);
}

/** For a page that never says who its person is: in another tab somebody signed out, or in. */
export function watchSession(onChange: () => void) {
  const listener = ({ data }: MessageEvent) => {
    if (data !== accountNotice) onChange();
  };
  channel?.addEventListener("message", listener);
  return () => channel?.removeEventListener("message", listener);
}

export const leavePage = (path?: string, notice?: Leaving["notice"]) => watch.leave({ path, notice });

// The person left an account by a route that is not of the session: the other tabs check theirs, and drop it.
export const tellAccountChange = () => channel?.postMessage(accountNotice);

// From here on this page sends nothing: it only keeps what is on the screen, to be copied.
function stopPage(): never {
  if (!stopped.signal.aborted) {
    stopped.abort();
    watch.stop(page?.account?.name);
  }
  throw new AccountChangedError("Another account is active in this session");
}

type CurrentUser = components["schemas"]["CurrentUserDto"];

// The accounts are left out until the person accepts the new terms, but the active one still counts.
export const activeAccountId = ({ workspace, pending_terms }: CurrentUser) =>
  (pending_terms?.outdated ? pending_terms.active_workspace_id : workspace?.id) ?? undefined;

export const suspendedAccount = ({ workspace, workspaces = [] }: CurrentUser) =>
  workspaces.find(({ id, is_suspended }) => is_suspended && id === workspace?.id);

export function confirmPerson(user: CurrentUser) {
  const { id, workspace, workspaces = [], pending_terms } = user;
  const toLeave = pending_terms?.agencies_to_leave ?? [];
  const nameOf = (accountId: string) => [...workspaces, ...toLeave].find((account) => account.id === accountId)?.name;
  const activeId = activeAccountId(user);
  const suspended = Boolean(suspendedAccount(user));
  page ??= { personId: id, account: activeId ? { id: activeId, name: nameOf(activeId) } : undefined, suspended };
  const { account, personId } = page;
  if (personId === id && account?.id === activeId) {
    if (suspended && !page.suspended) {
      // A new document: nothing read of the account stays in memory, nor in the pages that Next keeps hidden.
      watch.leave({ saysLoss: true });
      throw new Error("The account of this page was suspended");
    }
    page.suspended = suspended;
    page.isToLeave = toLeave.some((agency) => agency.id === activeId);
    return;
  }
  if (personId === id && pending_terms?.outdated) {
    // Any other account is never in the list, so only one that was there tells that the person left it.
    const hasLeft = page.isToLeave && !toLeave.some((agency) => agency.id === account?.id);
    watch.leave(
      hasLeft ? { lostAccount: { personId, name: account?.name, choosing: false } } : { saysLoss: true, path: "/" },
    );
    throw new Error("The account of this page is no longer the active one");
  }
  if (personId === id && account) {
    const own = workspaces.find((other) => other.id === account.id);
    if (own?.is_suspended) {
      // Never a still copy: nobody opens a suspended account, so what was read of it goes too.
      watch.leave({ saysLoss: true, path: "/", notice: { warning: `A conta ${own.name} está suspensa.` } });
      throw new Error("The account of this page was suspended");
    }
    if (workspace && own) stopPage();
    watch.leave({
      lostAccount: { personId, name: account.name, choosing: !workspace && workspaces.length > 0 },
    });
  } else watch.leave({});
  throw new Error("Another person signed in on this browser");
}

// False when the person may no longer see what is on the screen, or when that cannot be known: the page is dropped.
export async function checkPage() {
  try {
    const response = await send(new Request(new URL("/api/me", window.location.origin)));
    if (!response.ok) throw new Error(`Session check responded ${response.status}`);
    confirmPerson((await response.json()).data);
  } catch (error) {
    if (error instanceof AccountChangedError) return true;
    watch.leave({});
    return false;
  }
  return true;
}

async function confirmAccount(response: Response, isRead: boolean) {
  if (!page || (response.status !== 409 && response.status !== 403)) return;
  const body: components["schemas"]["ErrorBody"] | undefined = await response.clone().json().catch(() => undefined);
  const code = body?.error?.code;
  if (code === "terms_outdated") {
    watch.recheck();
    if (isRead) throw new TermsOutdatedError("The person has to accept the new terms");
    return;
  }
  if (!page.account) return;
  if (code === "account_suspended") {
    // It may be another account of the person, which stops them from creating one: the active one goes on.
    if (page.suspended || (await checkPage())) return;
    throw new Error("The account of this page was suspended");
  }
  if (code === "workspace_changed") {
    if (await checkPage()) stopPage();
    throw new Error("The person left the account of this page");
  }
  if (code !== "workspace_choice_required" && code !== "workspace_required") return;
  const { account, personId } = page;
  watch.leave({ lostAccount: { personId, name: account.name, choosing: code === "workspace_choice_required" } });
  throw new Error("The person left the account of this page");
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
  if (await changedSession(request, response)) {
    channel?.postMessage(new URL(request.url).pathname === switchRoute ? accountNotice : "person");
  }
  return response;
}

let refreshesHere = 0;

// Another value means that somebody refreshed: this tab, or another one, which only localStorage tells. Where the browser
// blocks it, each tab refreshes for itself, one at a time and with the cookie of the last refresh.
function refreshMark() {
  try {
    return `${refreshesHere} ${localStorage.getItem(refreshedAtKey)}`;
  } catch {
    return String(refreshesHere);
  }
}

function markRefresh() {
  refreshesHere++;
  try {
    localStorage.setItem(refreshedAtKey, String(Date.now()));
  } catch {}
}

async function refreshSession(url: string, mark: string) {
  if (refreshMark() !== mark) return true;
  const response = await globalThis.fetch(new URL("/api/sessions/refresh", url), {
    method: "POST",
    keepalive: true,
    signal: AbortSignal.timeout(10_000),
  });
  if (response.status === 401) return false;
  if (!response.ok) throw new Error(`Session refresh responded ${response.status}`);
  markRefresh();
  return true;
}

async function writeAsPagePerson(request: Request, transport: Transport) {
  if (!page) return transport(request);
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
  const switching = pathname === switchRoute;
  if (sessionRoutes.test(pathname) && !switching) return changeSession(request);
  if (!switching && pathname !== "/api/me") {
    if (stopped.signal.aborted) stopPage();
    request = new Request(request, { signal: AbortSignal.any([request.signal, stopped.signal]) });
  }
  if (signUpRoutes.test(pathname)) {
    // A signal given here replaces the one of the request, so both go together.
    return globalThis.fetch(request, { signal: AbortSignal.any([request.signal, AbortSignal.timeout(60_000)]) });
  }
  // Only compared by the server: the account this page was opened with, never the one that is active now.
  if (page?.account) request.headers.set("X-Workspace-Id", page.account.id);
  const attempt = async (copy: Request) => {
    if (switching) return changeSession(copy);
    const response = await (copy.method === "GET" ? transport(copy) : writeAsPagePerson(copy, transport));
    await confirmAccount(response, copy.method === "GET");
    return response;
  };
  const mark = refreshMark();
  const response = await attempt(request.clone());
  if (response.status !== 401) return response;
  const refreshed = await navigator.locks.request(sessionLock, () => refreshSession(request.url, mark));
  if (refreshed) return attempt(request);
  if (page) watch.leave({ signedOut: true });
  return response;
}
