import { readFileSync } from "node:fs";
import { afterEach, expect, it, vi } from "vitest";
import manifest from "./manifest";

vi.mock("next/server", () => ({ connection: async () => {} }));
afterEach(() => vi.unstubAllEnvs());

it("names the site and points to icons of the size it says", async () => {
  const { name, icons = [] } = await manifest();
  expect(name).toBe("Imobflix");
  expect(icons).toHaveLength(2);
  for (const { src, sizes } of icons) {
    const png = readFileSync(`app${src}`);
    expect(`${png.readUInt32BE(16)}x${png.readUInt32BE(20)}`).toBe(sizes);
  }
});

it("opens as an app of its own only where the notices with the site closed are on", async () => {
  vi.stubEnv("PUSH_NOTICES_ENABLED", "false");
  expect((await manifest()).display).toBe("browser");
  vi.stubEnv("PUSH_NOTICES_ENABLED", "true");
  expect((await manifest()).display).toBe("standalone");
});
