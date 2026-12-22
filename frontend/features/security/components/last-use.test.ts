import { describe, expect, it } from "vitest";
import { lastUse } from "./last-use";

const now = Date.parse("2026-12-21T15:00:00Z");

describe("lastUse", () => {
  it.each([
    ["2026-12-21T14:00:01Z", "Usada há menos de 1 hora"],
    ["2026-12-21T14:00:00Z", "Usada hoje"],
    ["2026-12-21T03:00:00Z", "Usada hoje"],
    ["2026-12-21T02:59:59Z", "Usada ontem"],
    ["2026-12-20T03:00:00Z", "Usada ontem"],
    ["2026-12-20T02:59:59Z", "Usada em 19/12/2026"],
  ])("says when %s was, by the Sao Paulo day", (iso, text) => {
    expect(lastUse(iso, now)).toBe(text);
  });
});
