import { expect, it, vi } from "vitest";
import { openChannel } from "./open-channel";

it("gives no channel, instead of breaking the page, where the browser refuses it", () => {
  vi.stubGlobal(
    "BroadcastChannel",
    class {
      constructor() {
        throw new DOMException("Denied", "SecurityError");
      }
    },
  );
  try {
    expect(openChannel("session")).toBeUndefined();
  } finally {
    vi.unstubAllGlobals();
  }
  const channel = openChannel("session");
  expect(channel?.name).toBe("session");
  channel?.close();
});
