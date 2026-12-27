import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, beforeEach, expect, it } from "vitest";
import { fileOf, noticesFile, packageNotices, pdfNotices, siteNotices } from "./notices";

let root = "";

beforeEach(() => {
  root = mkdtempSync(join(tmpdir(), "notices-"));
});
afterEach(() => rmSync(root, { recursive: true }));

function install(name: string, about: object, files: Record<string, string> = { LICENSE: `Text of ${name}` }) {
  const folder = join(root, "node_modules", name);
  mkdirSync(folder, { recursive: true });
  writeFileSync(join(folder, "package.json"), JSON.stringify({ name, license: "MIT", ...about }));
  for (const [file, text] of Object.entries(files)) writeFileSync(join(folder, file), text);
}

it("has in the site the notice of every dependency: after a change in them, run pnpm gen:notices", () => {
  expect(readFileSync(noticesFile, "utf8") === siteNotices(), "public/licencas.txt is old: run pnpm gen:notices").toBe(true);
});

it("follows what each package brings, and leaves out types, optional peers and what stays on the server", () => {
  install("next", { dependencies: { postcss: "1", inner: "1" } });
  install("inner", {
    dependencies: { "@types/inner": "1" },
    peerDependencies: { peer: "1", extra: "1" },
    peerDependenciesMeta: { extra: { optional: true } },
  });
  install("peer", { peerDependencies: { next: "1" } });
  expect(packageNotices(root, ["next"]).map(({ name }) => name)).toEqual(["next", "inner", "peer"]);
});

it("stops at a package without a text, not installed, or with a licence that asks for more than its notice", () => {
  install("silent", {}, { "README.md": "MIT" });
  install("strict", { license: "AGPL-3.0-only" });
  install("mixed", { license: "MIT AND MPL-2.0" });
  install("unsaid", { license: undefined });
  expect(() => packageNotices(root, ["silent"])).toThrow("silent has no licence text");
  expect(() => packageNotices(root, ["strict"])).toThrow("AGPL-3.0-only");
  expect(() => packageNotices(root, ["mixed"])).toThrow("MIT AND MPL-2.0");
  expect(() => packageNotices(root, ["unsaid"])).toThrow("unsaid has a licence that nobody read yet: none");
  expect(() => packageNotices(root, ["missing-here"])).toThrow("missing-here is not installed");
});

it("knows each piece that the PDF library brings minified, and stops at one that nobody read", () => {
  const sources = ["webpack://pdf.js/./src/core/jbig2.js", "webpack://pdf.js/./external/brotli/decode.js"];
  expect(pdfNotices(sources).map(({ name }) => name)).toEqual(["Brotli"]);
  expect(() => pdfNotices(["webpack://pdf.js/./external/novelty/index.js"])).toThrow("pdfjs-dist brings novelty");
  const file = readFileSync(noticesFile, "utf8");
  for (const name of ["Brotli", "pdf.js.jbig2", "pdf.js.openjpeg", "pdf.js.qcms"]) expect(file).toContain(`- ${name}\n`);
});

it("keeps the NOTICE beside the licence, and writes once the text that two packages share", () => {
  install("one", { license: "Apache-2.0" }, { LICENSE: "Same\r\ntext\n", NOTICE: "Made by One" });
  install("two", {}, { "license.md": "Shared" });
  install("three", {}, { LICENCE: "Shared\n" });
  const file = fileOf(packageNotices(root, ["two", "one", "three"]));
  expect(file).toContain("- one\n\nLicença: Apache-2.0\n\nSame\ntext\n\nMade by One\n");
  expect(file).toContain("- three\n- two\n\nLicença: MIT\n\nShared\n");
});
