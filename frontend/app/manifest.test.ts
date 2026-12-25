import { readFileSync } from "node:fs";
import { expect, it } from "vitest";
import manifest from "./manifest";

it("names the site and points to icons of the size it says", () => {
  const { name, icons = [] } = manifest();
  expect(name).toBe("Imobflix");
  expect(icons).toHaveLength(2);
  for (const { src, sizes } of icons) {
    const png = readFileSync(`app${src}`);
    expect(`${png.readUInt32BE(16)}x${png.readUInt32BE(20)}`).toBe(sizes);
  }
});
