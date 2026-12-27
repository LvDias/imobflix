import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { renderSignedIn } from "@/features/customers/shared/components/test-support";
import { server } from "@/test/server";
import { PushReminders, PushWatch } from "./push-reminders";

const address = "*/api/me/push-device";
const title = "Avisos com o Imobflix fechado";
const press = async (name: string) => userEvent.click(await screen.findByRole("button", { name }));
const says = (text: string) => waitFor(() => expect(screen.getByRole("status")).toHaveTextContent(text));

let isKnown: boolean;
let sent: unknown[];
let permission: NotificationPermission;
let kept: { unsubscribe: () => Promise<void>; toJSON: () => unknown; options: { applicationServerKey: ArrayBufferLike } } | null;

// The real keys have these bytes too, which are written otherwise in the address of a page.
const [serverKey, oldKey] = ["-_-_", "AAAA"];
const bytesOf = (key: string) =>
  Uint8Array.from(atob(key.replaceAll("-", "+").replaceAll("_", "/")), (letter) => letter.charCodeAt(0)).buffer;

const subscribe = vi.fn(async ({ applicationServerKey }: { applicationServerKey: string }) => {
  kept = {
    options: { applicationServerKey: bytesOf(applicationServerKey) },
    unsubscribe: async () => void (kept = null),
    toJSON: () => ({ endpoint: "https://push.example.com/a", keys: { p256dh: "key", auth: "secret" } }),
  };
  return kept;
});

beforeEach(() => {
  [isKnown, sent, permission, kept] = [false, [], "granted", null];
  subscribe.mockClear();
  const worker = { pushManager: { subscribe, getSubscription: async () => kept } };
  const container = { register: async () => worker, ready: Promise.resolve(worker), getRegistration: async () => worker };
  Object.defineProperty(navigator, "serviceWorker", { configurable: true, value: container });
  vi.stubGlobal("PushManager", class {});
  vi.stubGlobal("Notification", {
    get permission() {
      return permission;
    },
    requestPermission: async () => permission,
  });
  server.use(
    http.get(address, () => HttpResponse.json({ data: { public_key: serverKey, is_on: isKnown } })),
    http.put(address, async ({ request }) => {
      sent.push(await request.json());
      isKnown = true;
      return new HttpResponse(null, { status: 204 });
    }),
    http.delete(address, () => {
      isKnown = false;
      return new HttpResponse(null, { status: 204 });
    }),
  );
});

afterEach(() => {
  Reflect.deleteProperty(navigator, "serviceWorker");
  vi.unstubAllGlobals();
});

it("turns on with what the browser gave, and off in both places", async () => {
  renderSignedIn(<PushReminders />);
  await press("Ligar neste aparelho");
  await says("Avisos ligados neste aparelho.");
  expect(subscribe).toHaveBeenCalledWith({ userVisibleOnly: true, applicationServerKey: serverKey });
  expect(sent).toEqual([{ endpoint: "https://push.example.com/a", p256dh: "key", auth: "secret" }]);
  await press("Desligar neste aparelho");
  await says("Avisos desligados neste aparelho.");
  expect(kept).toBeNull();
  expect(isKnown).toBe(false);
});

it("says that the browser did not allow it, and sends nothing", async () => {
  permission = "denied";
  renderSignedIn(<PushReminders />);
  await press("Ligar neste aparelho");
  await says("O navegador não permitiu os avisos.");
  expect(subscribe).not.toHaveBeenCalled();
});

it("subscribes again by itself when the key of the server changed or the browser lost it", async () => {
  isKnown = true;
  for (const key of [oldKey, null]) {
    sent = [];
    kept = null;
    if (key) await subscribe({ applicationServerKey: key });
    subscribe.mockClear();
    const page = renderSignedIn(<PushWatch />);
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(subscribe).toHaveBeenCalledWith({ userVisibleOnly: true, applicationServerKey: serverKey });
    page.unmount();
  }
});

it("tries again later when the server did not take the new one", async () => {
  isKnown = true;
  server.use(http.put(address, () => new HttpResponse(null, { status: 500 })));
  renderSignedIn(<PushReminders />);
  expect(await screen.findByRole("button", { name: "Ligar neste aparelho" })).toBeVisible();
  expect(subscribe).toHaveBeenCalledTimes(1);
  expect(kept).toBeNull();
});

it.each([
  ["it is on, with the same key", true, "granted"],
  ["this person did not turn it on", false, "granted"],
  ["the browser no longer allows it", true, "denied"],
] as const)("never subscribes by itself when %s", async (_, known, allowed) => {
  await subscribe({ applicationServerKey: known && allowed === "granted" ? serverKey : oldKey });
  subscribe.mockClear();
  [isKnown, permission] = [known, allowed];
  renderSignedIn(<PushReminders />);
  const name = known && allowed === "granted" ? "Desligar neste aparelho" : "Ligar neste aparelho";
  expect(await screen.findByRole("button", { name })).toBeVisible();
  expect(subscribe).not.toHaveBeenCalled();
});

it("offers no button where the browser cannot, as an iPhone out of the home screen", async () => {
  Reflect.deleteProperty(navigator, "serviceWorker");
  renderSignedIn(<PushReminders />);
  expect(await screen.findByText(/este navegador não recebe avisos/)).toBeVisible();
  expect(screen.queryByRole("button")).not.toBeInTheDocument();
});

it("shows nothing while it is off in the server", async () => {
  let asked = 0;
  server.use(
    http.get(address, () => {
      asked += 1;
      return HttpResponse.json({ error: { code: "not_found", message: "Registro não encontrado." } }, { status: 404 });
    }),
  );
  renderSignedIn(<PushReminders />);
  await waitFor(() => expect(asked).toBe(1));
  expect(screen.queryByText(title)).not.toBeInTheDocument();
});
