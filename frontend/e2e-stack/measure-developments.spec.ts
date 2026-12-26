import { execFileSync } from "node:child_process";
import { randomUUID } from "node:crypto";
import { appendFileSync } from "node:fs";
import type { BrowserContext, Locator, Page } from "@playwright/test";
import { businessDate } from "../components/shared/business-date";
import { webUrl } from "./stack";
import { expect, get, send, shownAccount, signUpOwner, test, type Schemas } from "./test";

// Throwaway: a slow number never fails it. It fails only when something could not be measured.
test.describe.configure({ timeout: 40 * 60_000 });
test.use({ viewport: { width: 360, height: 780 }, isMobile: true, hasTouch: true, trace: "off" });

type Development = Schemas["DevelopmentDto"];
type List = Schemas["PriceListDetailDto"];

const PLANS = 100;
const LISTS = 10;
const IMAGES = 3;
const DEVELOPMENTS = 200;
const ROUNDS = 20;
const PAGE_ROUNDS = 5;
const postgres = "imobflix-e2e-postgres-1";

const lines: string[] = [];
function say(line: string) {
  console.log(line);
  lines.push(line);
}

const psql = (sql: string) =>
  execFileSync("docker", ["exec", postgres, "psql", "-U", "imobflix", "-v", "ON_ERROR_STOP=1", "-qtAc", sql], { encoding: "utf8" }).trim();

const sorted = (times: number[]) => [...times].sort((a, b) => a - b);
function median(times: number[]) {
  const all = sorted(times);
  const middle = all.length / 2;
  return all.length % 2 ? all[Math.floor(middle)] : (all[middle - 1] + all[middle]) / 2;
}
const both = (times: number[]) => `${median(times).toFixed(0)} | ${Math.max(...times).toFixed(0)}`;

/** Does all of them, a few at a time. */
async function each<Item>(items: Item[], atOnce: number, act: (item: Item, index: number) => Promise<unknown>) {
  let next = 0;
  await Promise.all(
    Array.from({ length: atOnce }, async () => {
      while (next < items.length) {
        const index = next++;
        await act(items[index], index);
      }
    }),
  );
}
const upTo = (count: number) => Array.from({ length: count }, (_, index) => index);

const pricesOf = (planIds: string[], base: number) =>
  planIds.map((floor_plan_id, index) => {
    const price_cents = (base + index * 7) * 1_000_00;
    return { floor_plan_id, price_cents, down_payment_cents: price_cents / 10, installment_cents: price_cents / 100 };
  });

async function register(context: BrowserContext, name: string, plans: number, lists: number) {
  const { id } = await send<Development>(context, "POST", "/developments", {
    action_id: randomUUID(),
    name,
    developer_name: "Construtora Exemplo",
    category: "apartment",
    state: "GO",
    city: "Goiânia",
    district: "Setor Inventado",
  });
  for (const index of upTo(plans)) {
    await send(context, "POST", `/developments/${id}/floor-plans`, {
      action_id: randomUUID(),
      floor_plan: {
        name: `Planta ${String(index + 1).padStart(3, "0")} com varanda`,
        category: "apartment",
        availability: index % 9 === 0 ? "few_units" : "available",
        bedrooms: 1 + (index % 4),
        suites: 1,
        bathrooms: 2,
        parking_spaces: 1 + (index % 2),
        private_area: String(45 + index),
      },
    });
  }
  let read = await get<Development>(context, `/developments/${id}`);
  const planIds = read.floor_plans.map((plan) => plan.id);
  let version = read.catalog_version;
  for (const index of upTo(lists)) {
    const saved = await send<List>(context, "POST", `/developments/${id}/price-lists`, {
      action_id: randomUUID(),
      catalog_version: version,
      starts_on: businessDate(-30 * (lists - index)),
      prices: pricesOf(planIds, 300 + index * 5),
    });
    version = saved.catalog_version;
  }
  read = await get<Development>(context, `/developments/${id}`);
  return { id, planIds, version: read.catalog_version };
}

/** Three drawings with the detail of a photo, or the preparation and the download would be too light. */
async function drawings(context: BrowserContext) {
  const page = await context.newPage();
  const files: Buffer[] = [];
  for (const seed of upTo(IMAGES)) {
    const text = await page.evaluate((hue) => {
      const canvas = Object.assign(document.createElement("canvas"), { width: 1600, height: 1200 });
      const draw = canvas.getContext("2d")!;
      for (let line = 0; line < 4000; line++) {
        draw.fillStyle = `hsl(${(hue * 120 + Math.random() * 60) % 360} 50% ${20 + Math.random() * 60}%)`;
        draw.fillRect(Math.random() * 1600, Math.random() * 1200, Math.random() * 160, Math.random() * 90);
      }
      return canvas.toDataURL("image/jpeg", 0.85);
    }, seed);
    files.push(Buffer.from(text.split(",")[1], "base64"));
  }
  await page.close();
  return files;
}

async function sendImage(context: BrowserContext, headers: Record<string, string>, album: string, file: Buffer, place: number) {
  const query = new URLSearchParams({ action_id: randomUUID(), batch_id: randomUUID(), place: String(place) });
  const response = await context.request.post(`${webUrl}/api${album}/photos?${query}`, {
    data: file,
    headers: { ...headers, "Content-Type": "application/octet-stream" },
  });
  expect(response.status(), await response.text()).toBe(201);
}

async function timed(name: string, act: (round: number) => Promise<number>) {
  const times: number[] = [];
  let bytes = 0;
  await act(-1);
  for (const round of upTo(ROUNDS)) {
    const since = performance.now();
    bytes = await act(round);
    times.push(performance.now() - since);
  }
  say(`| ${name} | ${both(times)} | ${(bytes / 1024).toFixed(0)} |`);
}

type Shown = { at: number; tasks: number[] };

/** Asks the page itself, at each frame, until it holds: when, since the navigation, and the long tasks until then. */
const until = (page: Page, selector: string, count: number) =>
  page.evaluate(
    ([wanted, least]) =>
      new Promise<Shown>((resolve, reject) => {
        const since = performance.now();
        const look = () => {
          if (document.querySelectorAll(wanted).length >= least) {
            // After the paint of this frame.
            requestAnimationFrame(() =>
              setTimeout(() => resolve({ at: performance.now(), tasks: (window as unknown as { longTasks: number[] }).longTasks }), 0),
            );
          } else if (performance.now() - since > 60_000) reject(new Error(`${wanted} did not show`));
          else requestAnimationFrame(look);
        };
        look();
      }),
    [selector, count] as const,
  );

/** The time from the finger on the screen until the page shows the answer. */
async function tapped(page: Page, target: Locator, selector: string, count: number) {
  await target.scrollIntoViewIfNeeded();
  await page.evaluate(() =>
    window.addEventListener("pointerdown", () => ((window as unknown as { tappedAt: number }).tappedAt = performance.now()), {
      capture: true,
      once: true,
    }),
  );
  const answered = until(page, selector, count);
  await target.tap();
  const { at } = await answered;
  return at - (await page.evaluate(() => (window as unknown as { tappedAt: number }).tappedAt));
}

test("a development with 100 floor plans", async ({ context }) => {
  await signUpOwner(context, "Ana");
  const headers = { Origin: webUrl, ...(await shownAccount(context)) };

  const others = upTo(DEVELOPMENTS - 1).map((index) => `Residencial Inventado ${String(index + 1).padStart(3, "0")}`);
  // The first one alone: the others are of the developer that it registers.
  await register(context, others[0], 5, 2);
  await each(others.slice(1), 6, (name) => register(context, name, 5, 2));
  const large = await register(context, "Residencial Grande Inventado", PLANS, LISTS);
  const one = `/developments/${large.id}`;
  const files = await drawings(context);
  const page1 = await get<Schemas["DevelopmentSummaryDto"][]>(context, "/developments?per_page=20");
  const albums = [
    ...large.planIds.flatMap((id) => files.map((file, place) => ({ album: `${one}/floor-plans/${id}`, file, place: place + 1 }))),
    ...page1.map(({ id }) => ({ album: `/developments/${id}`, file: files[0], place: 1 })),
  ];
  const sending = performance.now();
  // As many at once as one person may send.
  await each(albums, 2, ({ album, file, place }) => sendImage(context, headers, album, file, place));
  await expect
    .poll(() => psql("SELECT count(*) FROM properties.photos WHERE status = 'preparing'"), { timeout: 20 * 60_000, intervals: [3000] })
    .toBe("0");
  expect(psql("SELECT count(*) FROM properties.photos WHERE status = 'ready'")).toBe(String(albums.length));
  const read = await get<Development>(context, one);
  expect(read.floor_plans.filter(({ cover, photos_count, price }) => cover && price && photos_count === IMAGES)).toHaveLength(PLANS);
  expect(read.price_lists_count).toBe(LISTS);
  say(
    `${DEVELOPMENTS} developments; the large one with ${PLANS} floor plans, ${LISTS} price lists and ${PLANS * IMAGES} images of ${files
      .map((file) => (file.length / 1024).toFixed(0))
      .join(", ")} KB; ${albums.length} images sent and prepared in ${((performance.now() - sending) / 1000).toFixed(0)} s`,
  );
  psql("VACUUM ANALYZE");

  const ask = (path: string) => async () => {
    const response = await context.request.get(`${webUrl}/api${path}`, { headers });
    const body = await response.body();
    expect(response.status(), path).toBe(200);
    return body.length;
  };
  const reads: [string, string][] = [
    ["the page of the large development", one],
    ["the list, first page of 20", "/developments?per_page=20"],
    ["the list, last page", "/developments?per_page=20&page=10"],
    ["the list by price", "/developments?per_page=20&sort=price_asc"],
    ["the price lists of the large one", `${one}/price-lists`],
    ["one price list, for the form", `${one}/price-lists/${read.price_list!.id}`],
    ["the images of one floor plan", `${one}/floor-plans/${large.planIds[0]}/photos`],
  ];
  say(`\n| API, ${ROUNDS} times | median, ms | worst, ms | KB |\n|---|---|---|---|`);
  for (const [name, path] of reads) await timed(name, ask(path));

  // What the page could not show must not take away the numbers of saving.
  const problem = await measurePage(context, large.id).then(
    () => undefined,
    (error: unknown) => error,
  );

  // Last, because each one adds a list or 100 lines of history.
  let version = large.version;
  const write = async (method: "POST" | "PUT", path: string, data: object) => {
    const response = await context.request.fetch(`${webUrl}/api${path}`, { method, data, headers });
    const text = await response.text();
    expect(response.status(), text.slice(0, 500)).toBeLessThan(300);
    version = (JSON.parse(text) as { data: List }).data.catalog_version;
    return text.length;
  };
  say(`\n| Saving 100 prices, ${ROUNDS} times | median, ms | worst, ms | KB |\n|---|---|---|---|`);
  await timed("a new price list", (round) =>
    write("POST", `${one}/price-lists`, {
      action_id: randomUUID(),
      catalog_version: version,
      starts_on: businessDate(round + 2),
      prices: pricesOf(large.planIds, 400 + round),
    }),
  );
  await timed("a correction of all the prices", (round) =>
    write("PUT", `${one}/price-lists/${read.price_list!.id}`, {
      catalog_version: version,
      starts_on: read.price_list!.starts_on,
      prices: pricesOf(large.planIds, 500 + round),
    }),
  );
  if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, `${lines.join("\n")}\n`);

  for (const [name, path] of reads.slice(0, 4)) explain(name, await planned(ask(path)));
  explain(
    "a correction of all the prices",
    await planned(() =>
      write("PUT", `${one}/price-lists/${read.price_list!.id}`, {
        catalog_version: version,
        starts_on: read.price_list!.starts_on,
        prices: pricesOf(large.planIds, 700),
      }),
    ),
  );
  if (problem) throw problem;
});

async function measurePage(context: BrowserContext, id: string) {
  await context.addInitScript(() => {
    const tasks: number[] = [];
    (window as unknown as { longTasks: number[] }).longTasks = tasks;
    new PerformanceObserver((list) => tasks.push(...list.getEntries().map(({ duration }) => duration))).observe({
      type: "longtask",
      buffered: true,
    });
  });
  say(
    `\n| The page at 360 px, ${PAGE_ROUNDS} times after a first one | median, ms | worst, ms |\n|---|---|---|`,
  );
  for (const rate of [1, 4, 6]) {
    const found: Record<string, number[]> = {};
    const note = (name: string, value: number) => (found[name] ??= []).push(value);
    let first = "";
    for (const round of upTo(PAGE_ROUNDS + 1)) {
      const page = await context.newPage();
      const slow = await context.newCDPSession(page);
      await slow.send("Emulation.setCPUThrottlingRate", { rate });
      await page.goto(`/imoveis/empreendimentos/${id}`, { waitUntil: "commit" });
      const shown = await until(page, 'h3[id^="planta-"]', PLANS);
      const row = page.locator("li", { has: page.locator('h3[id^="planta-"]') }).first();
      const more = row.getByRole("button", { name: /^Mais ações/ });
      const answer = await tapped(page, more, 'li:has(h3[id^="planta-"]) button[aria-expanded="true"]', 1);
      const ready = await page.evaluate(() => performance.now());
      if (round === 0) first = `${shown.at.toFixed(0)} ms to show, ${answer.toFixed(0)} ms to answer`;
      else {
        note("until the 100 floor plans show", shown.at);
        note("the longest time the page is stuck while it opens", Math.max(0, ...shown.tasks));
        note("the first tap, until its answer shows", answer);
        note("from opening until the first tap is answered, with the time of the test to find the button", ready);
        const form = await tapped(page, page.getByRole("button", { name: "Nova tabela", exact: true }), "[role=dialog] fieldset input", PLANS * 3);
        note("“Nova tabela”, from the tap until the 300 fields show", form);
        const field = page.getByRole("dialog").getByLabel("Preço", { exact: true }).nth(50);
        await field.scrollIntoViewIfNeeded();
        await field.focus();
        await field.press("End");
        await page.evaluate(() => {
          const keys: number[] = [];
          (window as unknown as { keys: number[] }).keys = keys;
          window.addEventListener(
            "keydown",
            () => {
              const since = performance.now();
              requestAnimationFrame(() => setTimeout(() => keys.push(performance.now() - since), 0));
            },
            { capture: true },
          );
        });
        await field.press("Backspace");
        for (const key of ["1", "2", "3"]) await field.press(key, { delay: 100 });
        await expect.poll(() => page.evaluate(() => (window as unknown as { keys: number[] }).keys.length)).toBe(4);
        const keys = await page.evaluate(() => (window as unknown as { keys: number[] }).keys);
        note("the slowest key typed in a price", Math.max(...keys));
      }
      await page.close();
    }
    say(`| **processor ${rate} times slower**; the first time, with nothing kept: ${first} | | |`);
    for (const [name, times] of Object.entries(found)) say(`| ${name} | ${both(times)} |`);
  }
}

const explains = async (least: number) => {
  psql(`ALTER SYSTEM SET auto_explain.log_min_duration = ${least}`);
  psql("SELECT pg_reload_conf()");
  await new Promise((resolve) => setTimeout(resolve, 1500));
};

/** The plans of the queries of one request. A routine of the API may leave one of its own there. */
async function planned(act: () => Promise<unknown>) {
  await explains(0);
  const since = new Date().toISOString();
  await act();
  await new Promise((resolve) => setTimeout(resolve, 500));
  await explains(-1);
  const log = execFileSync("sh", ["-c", `docker logs --since ${since} ${postgres} 2>&1`], { encoding: "utf8", maxBuffer: 64 * 1024 * 1024 });
  return [...log.matchAll(/duration: ([\d.]+) ms {2}plan:([\s\S]*?)(?=\n\d{4}-\d\d-\d\d |$)/g)].map(([, ms, plan]) => ({ ms: Number(ms), plan }));
}

function explain(name: string, plans: { ms: number; plan: string }[]) {
  const total = plans.reduce((sum, { ms }) => sum + ms, 0);
  console.log(`\n#### ${name}: ${plans.length} queries, ${total.toFixed(0)} ms in the database, with the plans on`);
  for (const { ms, plan } of plans.sort((a, b) => b.ms - a.ms).slice(0, 2)) console.log(`\n${ms.toFixed(1)} ms${plan.slice(0, 5000)}`);
}
