import { createHash } from "node:crypto";
import { expect, it } from "vitest";
import { isValidDate } from "@/components/shared/business-date";
import { legalVersions, versionText } from "./legal";
import { legalTexts } from "./legal-texts";

const numbers = legalVersions.map(({ number }) => number);

// Without its line, nobody can accept a version, and from its day on nobody opens the account.
it("has the two texts of every version, and no text without a version", () => {
  expect(new Set(numbers).size).toBe(numbers.length);
  expect(Object.keys(legalTexts).sort()).toEqual([...numbers].sort());
});

// Whoever accepted a version accepted this text: a change, even of a comma, is another version. Add the line of a version in
// the commit that publishes it, with the value this test shows, and never change it. The final text is not 0.1: whoever
// accepted that one accepted the provisional text.
const published: Record<string, string> = {
  "0.1": "275fca2d9e591d330f1a761f0357bb1f93dbd9e27a8c910ffb9783c83c547733",
};

it("never changes a published version", () => {
  const hashes = legalVersions.map((version) => [
    version.number,
    createHash("sha256").update(JSON.stringify([version, legalTexts[version.number]])).digest("hex"),
  ]);
  expect(Object.fromEntries(hashes)).toEqual(published);
});

it("has the versions with a number and a day, the newest first", () => {
  for (const { number, effectiveOn } of legalVersions) {
    expect(number).toMatch(/^\d+(\.\d+)*$/);
    expect(isValidDate(effectiveOn)).toBe(true);
  }
  const days = legalVersions.map(({ effectiveOn }) => effectiveOn);
  expect(new Set(days).size).toBe(days.length);
  expect(days).toEqual([...days].sort().reverse());
});

it("says what changed in one to five lines, in every version after the first", () => {
  for (const { number, changes } of legalVersions.slice(0, -1)) {
    expect(changes.length, number).toBeGreaterThanOrEqual(1);
    expect(changes.length, number).toBeLessThanOrEqual(5);
    expect(changes.every((change) => change.trim())).toBe(true);
  }
  expect(legalVersions.at(-1)?.changes).toEqual([]);
});

it("has no empty section, and a title in each one after the first", () => {
  for (const text of Object.values(legalTexts).flatMap(({ terms, privacy }) => [terms, privacy])) {
    expect(text.length).toBeGreaterThan(0);
    for (const [index, { title, body }] of text.entries()) {
      if (index > 0) expect(title?.trim()).toBeTruthy();
      expect(body.length).toBeGreaterThan(0);
      expect(body.every((block) => block.length > 0 && [block].flat().every((line) => line.trim()))).toBe(true);
    }
  }
});

it("writes the day in words", () => {
  expect(versionText({ number: "1.0", effectiveOn: "2027-01-01", changes: [] })).toBe("Versão 1.0, de 1 de janeiro de 2027.");
});
