import { expect, it } from "vitest";
import type { Stage } from "../api/use-stages";
import { passage } from "./stage-rules";

const stage = (kind: Stage["kind"], id: string = kind): Stage => ({ id, kind, name: id });

it.each([
  ["new", "documentation", "move"],
  ["open", "closed", "close"],
  ["open", "lost", "lose"],
  ["lost", "open", "move"],
  ["lost", "closed", "refused"],
  ["closed", "open", "reopen"],
  ["closed", "lost", "refused"],
] as const)("from %s to %s is %s", (from, to, kind) => {
  expect(passage(stage(from), stage(to), true).kind).toBe(kind);
});

it("closes and reopens only with the permission, and orders any stage", () => {
  expect(passage(stage("open"), stage("closed"), false).kind).toBe("refused");
  expect(passage(stage("closed"), stage("open"), false).kind).toBe("refused");
  expect(passage(stage("closed"), stage("closed"), false).kind).toBe("move");
});
