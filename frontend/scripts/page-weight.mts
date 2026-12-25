// Run in frontend/, with the two versions built in RUNNER_TEMP: the JavaScript that opens each page, side by side.
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { gzipSync } from "node:zlib";

type Listed = { routes: { type: string; route: string; clientJs: { files: string[] } }[] };

const versions = ["pr185", "lot"];

function weigh(version: string) {
  const cwd = join(process.env.RUNNER_TEMP!, version, "frontend");
  const printed = execFileSync("node_modules/.bin/next", ["internal", "static-routes-info", "--json", "--files"], {
    cwd,
    encoding: "utf8",
    maxBuffer: 256 * 1024 * 1024,
  });
  const { routes } = JSON.parse(printed.slice(printed.indexOf("{"))) as Listed;
  const sizes = new Map<string, number>();
  const sizeOf = (file: string) => {
    if (!sizes.has(file)) sizes.set(file, gzipSync(readFileSync(join(cwd, ".next", file))).length / 1024);
    return sizes.get(file)!;
  };
  const pages = routes.filter(({ type }) => type === "app-page");
  const weights = new Map(pages.map(({ route, clientJs }) => [route, clientJs.files.reduce((sum, file) => sum + sizeOf(file), 0)]));
  if (!weights.size || [...weights.values()].includes(0)) throw new Error("A page without files: the format changed.");
  return weights;
}

const [pr185, lot] = versions.map(weigh);
const text = (weight?: number) => weight?.toFixed(1) ?? "-";
const growth = (route: string) => lot.get(route)! - (pr185.get(route) ?? NaN);

console.log("KB gzip: pr185 | lot | lot - pr185 | page");
for (const route of [...lot.keys()].sort((one, other) => (growth(other) || 0) - (growth(one) || 0))) {
  console.log([text(pr185.get(route)), text(lot.get(route)), pr185.has(route) ? text(growth(route)) : "new", route].join(" | "));
}
