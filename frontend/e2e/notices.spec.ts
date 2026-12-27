import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { expect, test } from "./test";

// Next gives a font of a file of ours the name of its constant.
const localFonts: Record<string, string> = { siteDisplayFont: "Federo" };

type SourceMap = { sources?: string[]; sections?: { map: SourceMap }[] };

const sourcesOf = ({ sources = [], sections = [] }: SourceMap): string[] => [
  ...sources,
  ...sections.flatMap(({ map }) => sourcesOf(map)),
];

// In pnpm the folder has the name of the package. A library may bring others inside, with only the usual path.
function packageOf(source: string) {
  const inNext = /\/next\/dist\/compiled\/((?:@[^/]+\/)?[^/]+)/.exec(source)?.[1];
  const installed = /\/\.pnpm\/(@?[^@/]+)@/.exec(source)?.[1].replace("+", "/");
  return inNext ?? installed ?? /\/node_modules\/((?:@[^/]+\/)?[^/]+)/.exec(source)?.[1];
}

test("the site gives the notice of all the code and fonts of others that it sends", async ({ page }) => {
  const folder = ".next/static";
  const files = readdirSync(folder, { recursive: true, encoding: "utf8" });
  const read = (file: string) => readFileSync(join(folder, file), "utf8");
  const sources = files.filter((file) => file.endsWith(".map")).flatMap((file) => sourcesOf(JSON.parse(read(file))));
  const packages = sources.map(packageOf).filter((name) => name !== undefined);
  const fonts = files
    .filter((file) => file.endsWith(".css"))
    .flatMap((file) => [...read(file).matchAll(/@font-face\s*{[^}]*?font-family:\s*["']?([^;"'}]+)/g)].map(([, name]) => localFonts[name] ?? name))
    .filter((name) => !name.endsWith(" Fallback"));
  // Without the maps of a build with E2E_FIXTURES nothing would be compared.
  expect(packages).toEqual(expect.arrayContaining(["react-dom", "pdfjs-dist", "core-js", "@radix-ui/react-dialog"]));
  expect(fonts).toEqual(expect.arrayContaining(["Geist", "Federo"]));

  await page.goto("/termos");
  const answered = page.waitForResponse("**/licencas.txt");
  await page.getByRole("link", { name: "Licenças de terceiros" }).click();
  const answer = await answered;
  expect(answer.status()).toBe(200);
  expect(answer.headers()["content-type"]).toMatch(/^text\/plain; charset=utf-8$/i);
  const named = new Set([...(await answer.text()).matchAll(/^- (.+)$/gm)].map(([, name]) => name));
  expect([...new Set([...packages, ...fonts])].filter((name) => !named.has(name))).toEqual([]);
});
