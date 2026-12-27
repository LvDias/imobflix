import "@testing-library/jest-dom/vitest";
import { cleanup, configure } from "@testing-library/react";
import { toast } from "sonner";
import { afterAll, afterEach, beforeAll, vi } from "vitest";
import { inDoubt } from "@/components/shared/in-doubt";
import { outsideContract } from "./contract";
import { server } from "./server";

configure({ asyncUtilTimeout: 5_000 });

// A question or a sheet takes the press at once. `just-opened.test.tsx` has the real wait, with `vi.unmock`.
vi.mock("@/lib/use-just-opened", () => ({ useJustOpened: () => false }));

// Drawing a PDF needs a real browser: `e2e/file-preview.spec.ts` does it.
vi.mock("@/features/customers/shared/components/pdf-page", () => ({ drawPdf: () => Promise.reject(new Error("no browser")) }));

// Kept before any test can install fake timers.
const realSetTimeout = globalThis.setTimeout;

let lock: Promise<unknown> = Promise.resolve();
Object.defineProperty(navigator, "locks", {
  value: {
    request: (_name: string, ...rest: unknown[]) => {
      const callback = rest.at(-1) as () => unknown;
      const held = lock.then(callback);
      lock = held.catch(() => {});
      return held;
    },
  },
});

window.ResizeObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
};
window.matchMedia ??= () => Object.assign(new EventTarget(), { matches: false }) as unknown as MediaQueryList;

let outside: string[] = [];
server.events.on("response:mocked", ({ request, response }) => {
  const found = outsideContract(request, response.status);
  if (found) outside.push(found);
});

beforeAll(() => server.listen({ onUnhandledFrame: "error" }));
afterEach(async () => {
  const isInDoubt = document.querySelector("[data-unconfirmed]") !== null;
  cleanup();
  // A form in doubt that goes away says so a little later (RecordForm), which would be in the next test.
  if (isInDoubt) await new Promise((resolve) => realSetTimeout(resolve, 300));
  // Or the next Toaster would show again the ones still active.
  toast.dismiss();
  inDoubt.clear();
  server.resetHandlers();
  localStorage.clear();
  const found = [...new Set(outside)];
  outside = [];
  if (found.length > 0) throw new Error(`A simulation is not like the API:\n${found.join("\n")}`);
});
// Focus is moved in a timer, sometimes after an answer that arrives when the last test is over.
// Those already due run while the document still exists, and no other starts.
afterAll(async () => {
  // A toast that closes leaves the screen 200 ms later, in a timer that already started.
  await new Promise((resolve) => realSetTimeout(resolve, toast.getHistory().length > 0 ? 300 : 0));
  server.close();
  globalThis.setTimeout = (() => 0) as unknown as typeof setTimeout;
});
