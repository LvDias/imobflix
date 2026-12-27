import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { expect, test } from "@playwright/test";

const files = join(__dirname, "../.next/static");

test("nothing that goes to the browser says where the API is in the private network", () => {
  test.skip(!existsSync(files), "only a production build has these files");
  const sent = readdirSync(files, { recursive: true, encoding: "utf8" }).filter((name) => /\.(js|css|json|map)$/.test(name));
  expect(sent.length).toBeGreaterThan(20);
  const telling = sent.filter((name) => /API_INTERNAL_URL|imobflix-api/.test(readFileSync(join(files, name), "utf8")));
  expect(telling).toEqual([]);
});
