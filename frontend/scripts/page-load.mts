// Run in frontend/, with the two versions built in RUNNER_TEMP: opens the seven pages on a phone with 4G, with nothing kept before.
import { spawn } from "node:child_process";
import { readFileSync } from "node:fs";
import { createSecureServer } from "node:http2";
import { request, type IncomingHttpHeaders } from "node:http";
import { join } from "node:path";
import { chromium, type Browser } from "@playwright/test";
import type { components, paths } from "../lib/api/schema";

type Schemas = components["schemas"];
type Asked = paths["/api/dashboard-numbers"]["post"]["requestBody"]["content"]["application/json"]["cards"][number];

// The slow 4G and the median phone of Lighthouse. The API answers in 50 ms, besides the network.
const network = { offline: false, latency: 150, downloadThroughput: (1.6 * 1024 * 1024) / 8, uploadThroughput: (750 * 1024) / 8 };
const cpuSlowdown = 4;
const apiDelay = 50;
const mostRounds = 5;
const measureFor = 7.5 * 60_000;
const longestLoad = 45_000;

const folder = process.env.RUNNER_TEMP!;
const id = (number: number) => `0193e0a0-0000-7000-8000-${String(number).padStart(12, "0")}`;
const each = <Item,>(count: number, make: (index: number) => Item) => Array.from({ length: count }, (_, index) => make(index));
const now = new Date().toISOString();
const today = new Intl.DateTimeFormat("en-CA", { timeZone: "America/Sao_Paulo" }).format(new Date());

// What the lot answers with everything new turned off. The older versions do not know some of the fields, and ignore them.
const me: Schemas["CurrentUserDto"] = {
  id: id(1),
  name: "Ana Exemplo",
  email: "ana@exemplo.com",
  phone: "+5511912345678",
  agency_creation_enabled: false,
  departures_enabled: false,
  properties_enabled: false,
  can_register_properties: false,
  developments_enabled: false,
  rental_months_enabled: false,
  workspaces: [{ id: id(2), name: "Conta Teste", kind: "individual", role: "owner", is_suspended: false }],
  workspace: {
    id: id(2),
    role: "owner",
    permissions: [
      "workspace:write", "member:write", "member:read", "audit:read", "billing:read", "finance:access", "finance:manage",
      "customer:read", "customer:write", "customer:document", "customer:manage", "deal:close",
    ],
  },
};
const label = { id: id(10), name: "Minha Casa Minha Vida", color: "blue" } as const;
const assignee = { id: me.id, name: me.name };
const stages: Schemas["StageDto"][] = [
  { id: id(20), kind: "new", name: "Novo" },
  { id: id(21), kind: "open", name: "Visita" },
  { id: id(22), kind: "documentation", name: "Documentação" },
  { id: id(23), kind: "closed", name: "Fechado" },
  { id: id(24), kind: "lost", name: "Perdido" },
];
const contacts = each(20, (index): Schemas["ContactDto"] => ({
  id: id(100 + index),
  version: 1,
  contact_type: "person",
  name: `Bia Inventada ${index + 1}`,
  whatsapp: "+5562900000001",
  email: "bia@exemplo.com",
  document: { type: "cpf", ending: "25" },
  street: "Rua Exemplo",
  number: "10",
  city: "Goiânia",
  state: "GO",
  profiles: ["buyer"],
  labels: [label],
  source: "agency_list",
  first_contact_on: today,
  legal_basis: "pre_contract",
}));
const customer = { contact_id: contacts[0].id, name: contacts[0].name };
const deals = each(20, (index): Schemas["DealCardDto"] => ({
  id: id(200 + index),
  version: 1,
  stage_id: stages[index % 3].id,
  customer,
  property_title: `Apartamento Exemplo ${index + 1}`,
  value_cents: 35_000_000,
  labels: [label],
  assignees: [assignee],
  checklist: { done: 3, total: 7 },
  is_late: false,
  has_removed_floor_plan: false,
  possible_duplicate: false,
  stopped_days: 2,
  updated_at: now,
}));
const followUps = each(5, (index): Schemas["FollowUpDto"] => ({
  id: id(300 + index),
  action: `Ligar para confirmar a visita ${index + 1}`,
  due_on: today,
  due_time: "23:30",
  contact: { id: contacts[0].id, name: contacts[0].name },
  deal: { id: deals[0].id, property_title: "Apartamento Exemplo 1" },
  assignee,
}));
const category = { id: id(70), name: "Marketing" };
const account = { id: id(71), name: "Banco Inventado" };
const entries = each(20, (index): Schemas["EntryDto"] => ({
  id: id(400 + index),
  version: 1,
  date: "2026-12-10",
  description: `Anúncio inventado ${index + 1}`,
  group: "expense",
  category,
  account,
  payment_method: "pix",
  amount: 4590,
  status: "settled",
  frequency: "once",
  origin: "manual",
  is_linked: false,
  has_hidden_side: false,
}));
const catalog: Schemas["CatalogDto"] = {
  accounts: [{ ...account, bank: "Banco Inventado", last_digits: "0042", version: 1 }],
  cards: [],
  categories: [{ ...category, group: "expense", version: 1 }],
  subcategories: [],
  ids_with_entries: [],
};
const books: Schemas["BookDto"][] = [{ id: "empresa", name: "Empresa Exemplo", kind: "business", version: 1, member_ids: [] }];
const listed = (data: unknown[], more = {}) => ({ data, meta: { page: 1, per_page: 20, total: data.length }, ...more });

// The ready panel, with a year of months and six parts in each chart.
const totals: Record<string, number> = { income: 4_300_000, expense: 1_471_000, result: 2_829_000 };
const numbersOf = ({ id, source, measures, group_by, period }: Asked): Schemas["DashboardNumbersDto"] => {
  const values = (part: number) => measures.map((measure) => Math.round((totals[measure] ?? 26) / (part + 2)));
  const parts = each(group_by === "month" ? 12 : 6, (part) =>
    group_by === "month"
      ? { key: `2026-${String(part + 1).padStart(2, "0")}`, label: `Mês ${part + 1} de 2026`, values: values(part) }
      : { key: id + part, label: `Parte ${part + 1}`, values: values(part) },
  );
  return {
    id,
    state: "ok",
    unit: source === "finance_results" ? "cents" : "count",
    from: period ? "2026-12-01" : null,
    to: period ? "2026-12-31" : null,
    group_label: group_by ? "Parte" : null,
    columns: measures.map((measure) => ({ label: measure, total: totals[measure] ?? 26, previous_total: null })),
    rows: group_by ? parts : null,
    is_whole: true,
    covers_everything: true,
    undated: null,
    counted: null,
    credit_card: null,
  };
};

// By the address after /api/, without the search.
const answers: [RegExp, unknown][] = [
  [/^me$/, { data: me }],
  [/^me\/rule-acceptances$/, listed([])],
  [/^contacts$/, listed(contacts)],
  [/^contacts\/birthdays$/, listed([])],
  [/^contacts\/[^/]+$/, { data: contacts[0] }],
  [/^contacts\/[^/]+\/arrival$/, { data: null }],
  [/^contacts\/[^/]+\/(timeline|consents)$/, listed([])],
  [/^deals$/, listed(deals, { counts: { open: deals.length, closed: 0 } })],
  [/^deals\/board$/, {
    data: stages.map((stage) => {
      const inStage = deals.filter(({ stage_id }) => stage_id === stage.id);
      return { stage, total: inStage.length, deals: inStage };
    }),
  }],
  [/^contact-documents$/, { data: [] }],
  [/^follow-ups$/, listed(followUps)],
  [/^stages$/, { data: stages }],
  [/^labels$/, { data: [{ ...label, contacts: 20, deals: 20 }] }],
  [/^members$/, listed([{ ...assignee, email: me.email, role: "owner", finance_granted: false, is_current_user: true }])],
  [/^profile$/, { data: { name: me.name, email: me.email, phone: me.phone } }],
  [/^departures$/, listed([])],
  [/^finance\/books$/, { data: books }],
  [/^finance\/members$/, { data: [] }],
  [/^finance\/charge-notices$/, { ...listed([]), books: [] }],
  [/^finance\/commissions$/, { ...listed([]), counts: { to_review: 0, issues: 0 } }],
  [/^finance\/books\/[^/]+\/cards$/, { data: [] }],
  [/^dashboards$/, { data: [] }],
  [/\/catalog$/, { data: catalog }],
  [/\/entries$/, listed(entries, { totals: { income: 0, expense: 91_800, investment: 0, redemption: 0, contribution: 0, withdrawal: 0 } })],
];

// Ready: the marker, which only the API gives, is on the page, and React already answers to the control. In Entrar, the form is enabled.
const someControl = "main a[href], main button";
const pages: { name: string; path: string; marker: string; control: string; signedOut?: boolean; onlyIn?: string }[] = [
  { name: "Entrar", path: "/entrar", marker: "Entrar", control: "main button[type=submit]", signedOut: true },
  { name: "Início", path: "/", marker: followUps[0].action, control: someControl },
  { name: "Clientes", path: "/clientes", marker: contacts[0].name, control: someControl },
  { name: "Ficha", path: `/clientes/${contacts[0].id}`, marker: contacts[0].name, control: someControl },
  { name: "Negócios", path: "/negocios", marker: deals[0].property_title!, control: someControl },
  { name: "Lançamentos", path: "/financeiro/lancamentos?livro=empresa&ano=2026&mes=12", marker: entries[0].description, control: someControl },
  // The margin, which the page counts from the numbers of the API. Before the lot there was no such page.
  { name: "Painel", path: "/painel", marker: "65,79%", control: someControl, onlyIn: "lot" },
];

let signedOut = false;
const unanswered = new Set<string>();

// Next behind HTTP/2, as the published site is, and the API in the same address.
async function serve(name: string, port: number) {
  const behind = port + 100;
  const next = spawn("node", [".next/standalone/server.js"], {
    cwd: join(folder, name, "frontend"),
    env: { ...process.env, PORT: String(behind), HOSTNAME: "127.0.0.1", NODE_ENV: "production" },
    stdio: ["ignore", "ignore", "inherit"],
  });
  for (let tries = 0; ; tries++) {
    if (await fetch(`http://127.0.0.1:${behind}/entrar`).then(({ ok }) => ok, () => false)) break;
    if (tries === 60) throw new Error(`${name} did not start.`);
    await new Promise((resolve) => setTimeout(resolve, 500));
  }
  const front = createSecureServer({ key: readFileSync(join(folder, "key.pem")), cert: readFileSync(join(folder, "cert.pem")) }, (incoming, outgoing) => {
    outgoing.on("error", () => {});
    if (incoming.url.startsWith("/api/")) {
      const address = incoming.url.slice("/api/".length).split("?")[0];
      const known = signedOut ? undefined : answers.find(([pattern]) => pattern.test(address));
      if (incoming.method === "POST" && address === "dashboard-numbers" && !signedOut) {
        let sent = "";
        incoming.on("data", (piece) => (sent += piece));
        incoming.on("end", () =>
          setTimeout(() => {
            if (outgoing.destroyed) return;
            const { cards } = JSON.parse(sent) as { cards: Asked[] };
            outgoing.writeHead(200, { "content-type": "application/json" });
            outgoing.end(JSON.stringify({ data: cards.map(numbersOf) }));
          }, apiDelay),
        );
        return;
      }
      const found = incoming.method === "GET" ? known : undefined;
      if (!found && !signedOut) unanswered.add(`${name}: ${incoming.method} ${address}`);
      const missing = signedOut && address !== "opened-invitation" ? 401 : 404;
      setTimeout(() => {
        if (outgoing.destroyed) return;
        outgoing.writeHead(found ? 200 : missing, { "content-type": "application/json" });
        outgoing.end(JSON.stringify(found ? found[1] : { error: { code: missing === 401 ? "unauthorized" : "not_found", message: "Não encontrado" } }));
      }, apiDelay);
      return;
    }
    const headers: IncomingHttpHeaders = Object.fromEntries(Object.entries(incoming.headers).filter(([key]) => !key.startsWith(":")));
    const passed = request({ port: behind, host: "127.0.0.1", method: incoming.method, path: incoming.url, headers: { ...headers, host: `localhost:${port}` } }, (answer) => {
      const { connection, "keep-alive": keepAlive, "transfer-encoding": encoding, ...kept } = answer.headers;
      void [connection, keepAlive, encoding];
      if (outgoing.destroyed) return void answer.resume();
      outgoing.writeHead(answer.statusCode!, kept);
      answer.pipe(outgoing);
    });
    passed.on("error", () => outgoing.destroy());
    incoming.pipe(passed);
  });
  await new Promise<void>((resolve) => front.listen(port, resolve));
  return () => {
    next.kill();
    front.close();
  };
}

type Load = { ready: number; painted: number; scripts: number; allScripts?: number; everything?: number };

async function load(browser: Browser, port: number, target: (typeof pages)[number], untilQuiet: boolean): Promise<Load> {
  signedOut = Boolean(target.signedOut);
  const context = await browser.newContext({
    ignoreHTTPSErrors: true,
    viewport: { width: 360, height: 800 },
    deviceScaleFactor: 3,
    isMobile: true,
    hasTouch: true,
  });
  try {
    const page = await context.newPage();
    await page.addInitScript(({ marker, control }) => {
      const watch = setInterval(() => {
        const answers = [...document.querySelectorAll(control)].some(
          (element) => !element.matches(":disabled") && Object.keys(element).some((key) => key.startsWith("__reactProps$")),
        );
        if (!answers || !document.querySelector("main")?.textContent?.includes(marker)) return;
        clearInterval(watch);
        Object.assign(window, { readyAt: performance.now() });
      }, 50);
    }, { marker: target.marker, control: target.control });

    const session = await context.newCDPSession(page);
    await session.send("Network.enable");
    await session.send("Network.emulateNetworkConditions", network);
    await session.send("Emulation.setCPUThrottlingRate", { rate: cpuSlowdown });
    const files = new Map<string, { script: boolean; bytes: number; at: number }>();
    const open = new Set<string>();
    let startedAt = 0;
    let lastAt = Date.now();
    session.on("Network.requestWillBeSent", ({ requestId, request: { url }, timestamp }) => {
      startedAt ||= timestamp;
      lastAt = Date.now();
      open.add(requestId);
      files.set(requestId, { script: new URL(url).pathname.endsWith(".js"), bytes: 0, at: Infinity });
    });
    session.on("Network.loadingFinished", ({ requestId, encodedDataLength, timestamp }) => {
      lastAt = Date.now();
      open.delete(requestId);
      Object.assign(files.get(requestId) ?? {}, { bytes: encodedDataLength, at: (timestamp - startedAt) * 1000 });
    });
    session.on("Network.loadingFailed", ({ requestId }) => void open.delete(requestId));

    await page.goto(`https://localhost:${port}${target.path}`, { waitUntil: "commit", timeout: longestLoad });
    try {
      await page.waitForFunction(() => "readyAt" in window, undefined, { timeout: longestLoad, polling: 200 });
    } catch {
      const shown = await page.evaluate(() => `${location.pathname} ${document.body?.innerText.replace(/\s+/g, " ").slice(0, 400)}`);
      throw new Error(`never ready. On the screen: ${shown}`);
    }
    const { ready, painted, waited } = await page.evaluate(() => {
      const [opened] = performance.getEntriesByType("navigation") as PerformanceNavigationTiming[];
      return {
        ready: (window as unknown as { readyAt: number }).readyAt,
        painted: performance.getEntriesByName("first-contentful-paint")[0]?.startTime ?? NaN,
        waited: opened.responseStart - opened.requestStart,
      };
    });
    if (waited < network.latency * 0.9) throw new Error(`the network was not slowed down: the first answer came in ${waited.toFixed(0)} ms`);

    const sum = (which: { bytes: number }[]) => which.reduce((total, { bytes }) => total + bytes, 0) / 1024;
    // The links of the menu are loaded ahead when the page is idle: it costs data, but nobody waits for it.
    const limit = Date.now() + 15_000;
    while (untilQuiet && Date.now() < limit && (open.size || Date.now() - lastAt < 1500)) await page.waitForTimeout(100);
    const scripts = [...files.values()].filter(({ script }) => script);
    return {
      ready,
      painted,
      scripts: sum(scripts.filter(({ at }) => at <= ready)),
      ...(untilQuiet && { allScripts: sum(scripts), everything: sum([...files.values()]) }),
    };
  } finally {
    await context.close();
  }
}

const versions = [["pr185", 3201], ["lot", 3202]] as const;
const middle = (values: number[]) => values.sort((one, other) => one - other)[Math.floor((values.length - 1) / 2)];
const seconds = (ms: number) => (ms / 1000).toFixed(1);

const stops: (() => void)[] = [];
for (const [name, port] of versions) stops.push(await serve(name, port));
const browser = await chromium.launch({ channel: "chrome" });
const loads = new Map<string, Load[]>();
const failures = new Map<string, string>();
const startedAt = Date.now();
let rounds = 0;
// Side by side in each round, so a slow moment of the machine falls on the two.
while (rounds < mostRounds && Date.now() - startedAt < measureFor) {
  for (const target of pages) {
    for (const [name, port] of versions) {
      if (target.onlyIn && target.onlyIn !== name) continue;
      const key = `${target.name} ${name}`;
      if (failures.has(key)) continue;
      try {
        loads.set(key, [...(loads.get(key) ?? []), await load(browser, port, target, rounds === 0)]);
      } catch (error) {
        failures.set(key, String(error));
        console.log(`FAILED ${key}: ${String(error)}`);
      }
    }
  }
  rounds++;
  console.log(`round ${rounds}, ${seconds(Date.now() - startedAt)} s`);
}
await browser.close();
stops.forEach((stop) => stop());

console.log(`\n${rounds} rounds. Medians, and the shortest and the longest wait. KB as they came through the network.`);
console.log("page | version | seconds until ready | first paint | KB of JS until ready | KB of JS in all | KB of everything");
for (const { name: page, onlyIn } of pages) {
  for (const [version] of versions) {
    if (onlyIn && onlyIn !== version) continue;
    const all = loads.get(`${page} ${version}`);
    if (!all || failures.has(`${page} ${version}`)) {
      console.log(`${page} | ${version} | FAILED`);
      continue;
    }
    const ready = all.map((one) => one.ready);
    console.log(
      [
        page,
        version,
        `${seconds(middle(ready))} (${seconds(Math.min(...ready))} to ${seconds(Math.max(...ready))})`,
        seconds(middle(all.map((one) => one.painted))),
        middle(all.map((one) => one.scripts)).toFixed(0),
        all[0].allScripts!.toFixed(0),
        all[0].everything!.toFixed(0),
      ].join(" | "),
    );
  }
}
// An answer that is missing would be measured as an error on the page.
if (unanswered.size) console.log(`\nAsked of the API and not answered:\n${[...unanswered].sort().join("\n")}`);
process.exit(failures.size ? 1 : 0);
