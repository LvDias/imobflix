import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { renderSignedIn } from "@/features/customers/shared/components/test-support";
import { server } from "@/test/server";
import { PushReminders } from "./push-reminders";

const address = "*/api/me/push-device";
const title = "Avisos com o Imobflix fechado";
const press = async (name: string) => userEvent.click(await screen.findByRole("button", { name }));
const says = (text: string) => waitFor(() => expect(screen.getByRole("status")).toHaveTextContent(text));

let isKnown: boolean;
let sent: unknown[];
let permission: NotificationPermission;
let kept: { unsubscribe: () => Promise<void>; toJSON: () => unknown } | null;

const subscribe = vi.fn(async () => {
  kept = {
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
    http.get(address, () => HttpResponse.json({ data: { public_key: "public", is_on: isKnown } })),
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
  expect(subscribe).toHaveBeenCalledWith({ userVisibleOnly: true, applicationServerKey: "public" });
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

it("is off when the browser lost what the server still has", async () => {
  isKnown = true;
  renderSignedIn(<PushReminders />);
  expect(await screen.findByRole("button", { name: "Ligar neste aparelho" })).toBeVisible();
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
