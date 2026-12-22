import { describe, expect, it } from "vitest";
import { actionLabel, channelLabel, formatDate, hasChanges } from "./format";

describe("audit format", () => {
  it("formats dates in São Paulo time without a comma", () => {
    expect(formatDate("2026-12-21T17:05:00Z")).toBe("21/12/2026 14:05");
  });

  it("labels known channels and actions, passes unknown through", () => {
    expect(channelLabel("mcp")).toBe("Assistente de IA");
    expect(channelLabel("fax")).toBe("fax");
    expect(actionLabel("created")).toBe("Criou");
    expect(actionLabel("reveal")).toBe("Consultou");
    expect(actionLabel("revealed")).toBe("Consultou");
    expect(actionLabel("merged")).toBe("merged");
  });

  it("treats null and empty objects as no changes", () => {
    expect(hasChanges({})).toBe(false);
    expect(hasChanges(null)).toBe(false);
    expect(hasChanges([])).toBe(false);
    expect(hasChanges({ name: ["a", "b"] })).toBe(true);
  });
});
