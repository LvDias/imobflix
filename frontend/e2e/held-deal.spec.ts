import type { BrowserContext, Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { dealCounts } from "./deal-counts";
import { expectAccessible } from "./axe";
import { asAgency, expect, owner, test } from "./test";
import { openContactRows } from "./record-rows";

test.beforeEach(({ context }) => openContactRows(context));

type Schemas = components["schemas"];

const until = "2027-01-10";
const customer = { contact_id: "0193e0a0-0000-7000-8000-0000000000b1", name: "Bia Inventada de Sobrenome Comprido ".repeat(3).trim() };
const broker = "Caio Teste de Sobrenome Bastante Comprido ".repeat(2).trim();
const stage: Schemas["StageDto"] = { id: "0193e0a0-0000-7000-8000-0000000000f1", kind: "new", name: "Novo" };
const deal: Schemas["DealDto"] = {
  id: "0193e0a0-0000-7000-8000-0000000000d1",
  version: 1,
  stage_id: stage.id,
  property_title: "Apartamento Exemplo no Residencial Inventado",
  value_cents: 35_000_000,
  fee: null,
  assignees: [],
  labels: [],
  is_link_unavailable: false,
  leads: [],
  erasure_request_ids: [],
  missing: null,
  parties: [{ ...customer, role: "buyer", whatsapp: "+5562999990000", is_main: true }],
  is_late: true,
  stopped_days: 9,
  possible_duplicate: false,
  created_at: "2026-12-01T15:00:00Z",
  updated_at: "2026-12-01T15:00:00Z",
};
const contact: Schemas["ContactDto"] = {
  id: customer.contact_id,
  version: 1,
  contact_type: "person",
  name: customer.name,
  whatsapp: "+5562999990000",
  profiles: ["buyer"],
  labels: [],
  first_contact_on: "2026-12-01",
  legal_basis: "pre_contract",
  origin: { ownership: "broker", owner_id: "caio", assignee_id: null, changed_by_others: [] },
};
const stages: Schemas["StageDto"][] = [
  stage,
  { id: "0193e0a0-0000-7000-8000-0000000000f2", kind: "closed", name: "Fechado" },
  { id: "0193e0a0-0000-7000-8000-0000000000f3", kind: "lost", name: "Perdido" },
];
const members: Schemas["MemberDto"][] = [
  { id: "ana", name: owner.name, email: owner.email, role: "owner", is_current_user: true, finance_granted: false },
];

async function serve(page: Page, broker_name: string | null = broker) {
  await asAgency(page);
  const card: Schemas["DealCardDto"] = {
    ...deal,
    customer,
    checklist: { done: 0, total: 0 },
    has_removed_floor_plan: false,
    held_until: until,
  };
  const free = { ...card, id: "0193e0a0-0000-7000-8000-0000000000d2", customer: { ...customer, name: "Davi Teste" }, held_until: null };
  const hold = { until, broker_name, customer_leaves: true, deal_leaves: true, leaves_outside_deal: false, property_leaves: false, leaving_contact_ids: [customer.contact_id] };
  await page.route("**/api/**", (route) => {
    const path = new URL(route.request().url()).pathname.replace("/api/", "");
    const answer = (data: unknown, total = 0) => route.fulfill({ json: { data, meta: { page: 1, per_page: 20, total } } });
    if (path === "me") return route.fallback();
    if (path === "members") return answer(members, 1);
    if (path === "stages") return answer(stages);
    if (path === "deals/board") return answer([{ stage, deals: [card, free], total: 2 }]);
    if (path === "deals") return route.fulfill({ json: { data: [card, free], meta: { page: 1, per_page: 20, total: 2 }, counts: dealCounts([card, free]) } });
    if (path === `deals/${deal.id}`) return answer({ ...deal, hold });
    if (path === `contacts/${contact.id}`) return answer({ ...contact, hold: { until, broker_name } });
    return answer([]);
  });
}

async function open(page: Page, path: string, width: number, colorScheme: "light" | "dark") {
  await page.setViewportSize({ width, height: 800 });
  await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
  await page.goto(path);
}

// A badge never wraps, so what does not fit would be cut without a scroll of the page.
async function expectWholeBadge(page: Page) {
  const badge = page.locator("[data-slot=badge]").filter({ hasText: "Retido até 10/01/2027", visible: true });
  await expect(badge).toHaveCount(1);
  expect(await badge.evaluate((element) => element.scrollWidth - element.clientWidth)).toBeLessThanOrEqual(1);
}

for (const width of [320, 360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    for (const [view, path] of [["board", "/negocios"], ["list", "/negocios?ver=lista"]] as const) {
      test(`the ${view} marks only the held deal at ${width}px ${colorScheme}`, async ({ page }) => {
        await serve(page);
        await open(page, path, width, colorScheme);
        await expectWholeBadge(page);
        await expectAccessible(page, width);
      });
    }

    for (const [who, name] of [["a name", broker], ["no name", null]] as const) {
      test(`the deal and the customer say until when, with ${who}, at ${width}px ${colorScheme}`, async ({ page }) => {
        await serve(page, name);
        await open(page, `/negocios/${deal.id}`, width, colorScheme);
        const notice = page.getByRole("note").filter({ hasText: "Retido até o fim do dia" });
        const whoLeft = name ? `${name}, que trouxe este cliente,` : "O corretor que trouxe este cliente";
        await expect(notice).toContainText(
          `Retido até o fim do dia 10/01/2027. ${whoLeft} saiu da imobiliária. Se o negócio não fechar até lá, o cliente e o negócio são entregues ao corretor. Use os dados do cliente só para este negócio.`,
        );
        await expect(notice.getByRole("button", { name: `Liberar negócio de ${customer.name}` })).toBeVisible();
        await expectWholeBadge(page);
        await expectAccessible(page, width);

        await page.goto(`/clientes/${contact.id}`);
        await expect(notice).toHaveText(
          `Retido até o fim do dia 10/01/2027. ${whoLeft} saiu da imobiliária. Se o negócio não fechar até lá, o cliente é entregue ao corretor. Use os dados do cliente só para este negócio.`,
        );
        await expect(page.getByRole("region", { name: "Atendimento" })).toBeVisible();
        await expect(page.getByRole("button", { name: "Pedir mudança" })).toHaveCount(0);
        await expectAccessible(page, width);
      });
    }

    test(`a closed deal names who left with the broker, without a link, at ${width}px ${colorScheme}`, async ({ page }) => {
      await serve(page);
      const [party] = deal.parties;
      const data = { ...deal, is_late: false, closed_on: "2026-12-20", parties: [{ ...party, whatsapp: null, left_on: "2026-12-21" }] };
      await page.route(`**/api/deals/${deal.id}`, (route) => route.fulfill({ json: { data } }));
      await open(page, `/negocios/${deal.id}`, width, colorScheme);
      const parties = page.getByRole("region", { name: "Participantes" });
      await expect(parties.getByText("O cadastro foi entregue ao corretor em 21/12/2026.")).toBeVisible();
      await expect(parties.getByRole("link")).toHaveCount(0);
      await expectAccessible(page, width);
    });

    test(`losing, closing and releasing say what leaves first, at ${width}px ${colorScheme}`, async ({ page }) => {
      await serve(page);
      const ready = {
        ...deal,
        fee: { typed: "percentage", percentage: "2.6000", amount_cents: 910_000 },
        missing: { deal: [], contacts: [] },
        hold: { until, broker_name: broker, customer_leaves: true, deal_leaves: true, leaves_outside_deal: false, property_leaves: true, leaving_contact_ids: [customer.contact_id] },
      };
      await page.route(`**/api/deals/${deal.id}`, (route) => route.fulfill({ json: { data: ready } }));
      const released: unknown[] = [];
      await page.route(`**/api/deals/${deal.id}/release`, (route) => {
        released.push(route.request().postDataJSON());
        return route.fulfill({ status: 204 });
      });
      await open(page, `/negocios/${deal.id}`, width, colorScheme);

      for (const [action, warning] of [
        ["Marcar como perdido", "o cliente e o negócio saem da imobiliária na hora"],
        ["Fechar negócio", "O negócio fechado fica na imobiliária."],
      ] as const) {
        const sheet = page.getByRole("dialog");
        if (action === "Fechar negócio") await page.getByRole("button", { name: action }).click();
        else {
          await page.getByRole("button", { name: "Mover para" }).click();
          await sheet.getByRole("radio", { name: "Perdido" }).click();
          await sheet.getByRole("button", { name: "Mover" }).click();
        }
        const note = sheet.getByRole("note").filter({ hasText: warning });
        await expect(note).toContainText("Um imóvel do corretor também sai da imobiliária.");
        await expect(sheet.getByRole("button", { name: action })).toHaveAccessibleDescription(new RegExp(warning));
        await expectAccessible(page, width);
        await sheet.getByRole("button", { name: "Cancelar" }).click();
        await expect(sheet).toHaveCount(0);
      }

      await page.getByRole("button", { name: /^Liberar/ }).click();
      const dialog = page.getByRole("alertdialog");
      await expect(dialog).toContainText("O cliente e o negócio saem da imobiliária agora");
      await expectAccessible(page, width);
      const otherTab = await page.context().newPage();
      await serve(otherTab);
      let hasLeft = false;
      for (const tab of [page, otherTab]) {
        await tab.route("**/api/deals/board**", (route) =>
          hasLeft ? route.fulfill({ json: { data: [{ stage, deals: [], total: 0 }] } }) : route.fallback(),
        );
        await tab.route(/\/api\/deals(\?|$)/, (route) =>
          hasLeft ? route.fulfill({ json: { data: [], meta: { page: 1, per_page: 20, total: 0 } } }) : route.fallback(),
        );
      }
      await otherTab.goto("/negocios");
      await expect(otherTab.getByText(customer.name).filter({ visible: true }).first()).toBeVisible();
      hasLeft = true;
      await dialog.getByRole("button", { name: "Liberar" }).click();
      await expect(page).toHaveURL(/\/negocios$/);
      await expect(
        page.getByText("Negócio liberado. O cliente foi entregue ao corretor. Um imóvel do corretor também saiu da imobiliária."),
      ).toBeVisible();
      await expect(otherTab.getByText(customer.name)).toHaveCount(0);
      expect(released).toEqual([
        { version: 1, confirms_customer_leaves: true, confirms_deal_leaves: true, confirms_property_leaves: true },
      ]);
    });
  }
}

type Action = "lose" | "close" | "release";
const other: Schemas["ContactDto"] = { ...contact, id: "0193e0a0-0000-7000-8000-0000000000b2", name: "Davi Teste" };
const otherDeal: Schemas["DealDto"] = {
  ...deal,
  id: "0193e0a0-0000-7000-8000-0000000000d2",
  parties: [{ ...deal.parties[0], contact_id: other.id, name: other.name }],
};
const done = { lose: "Negócio marcado como perdido.", close: "Negócio fechado.", release: "Negócio liberado." };

async function serveLeaving(context: BrowserContext, { dealLeaves = true, answered = Promise.resolve() } = {}) {
  let action: string | undefined;
  await context.route("**/api/**", async (route) => {
    const url = new URL(route.request().url());
    const path = url.pathname.replace("/api/", "");
    const answer = (data: unknown, total = 0) => route.fulfill({ json: { data, meta: { page: 1, per_page: 20, total } } });
    const notFound = () => route.fulfill({ status: 404, json: { error: { code: "not_found", field: null, message: "Não encontrado" } } });
    if (path.startsWith("finance") || path === "assistant") return route.fallback();
    if (path.startsWith(`deals/${deal.id}/`) && route.request().method() === "POST") {
      await answered;
      action = path.split("/").at(-1);
      return action === "release" ? route.fulfill({ status: 204 }) : answer({ ...deal, version: 2 });
    }
    const isGone = Boolean(action) && action !== "close" && dealLeaves;
    const held: Schemas["DealDto"] = {
      ...deal,
      fee: { typed: "percentage", percentage: "2.6000", amount_cents: 910_000 },
      missing: { deal: [], contacts: [] },
      hold: { until, broker_name: broker, customer_leaves: true, deal_leaves: dealLeaves, leaves_outside_deal: false, property_leaves: false, leaving_contact_ids: [contact.id] },
    };
    const stayed: Schemas["DealDto"] = {
      ...deal,
      version: 2,
      stage_id: stages.find(({ kind }) => kind === { lose: "lost", close: "closed" }[String(action)])?.id ?? stage.id,
      closed_on: action === "close" ? "2026-12-24" : null,
      parties: [{ ...deal.parties[0], name: "Nome lido depois da entrega", whatsapp: null, left_on: "2026-12-24" }],
    };
    const current = action ? stayed : held;
    const cards = [...(isGone ? [] : [current]), otherDeal].map((one) => {
      const [{ contact_id, name }] = one.parties;
      return { ...one, customer: { contact_id, name }, checklist: { done: 0, total: 0 }, held_until: one.hold?.until ?? null };
    });
    if (path === "me") {
      const workspaces = owner.workspaces?.map((account) => ({ ...account, name: "Imobiliária Exemplo", kind: "agency" }));
      return answer({ ...owner, workspaces });
    }
    if (path === "members") return answer(members, 1);
    if (path === "stages") return answer(stages);
    if (path === "deals/board") {
      return answer(stages.map((one) => ({ stage: one, deals: cards.filter(({ stage_id }) => stage_id === one.id), total: 1 })));
    }
    if (path === "deals") {
      const contactId = url.searchParams.get("contact_id");
      const data = cards.filter((one) => !contactId || one.customer.contact_id === contactId);
      return route.fulfill({ json: { data, meta: { page: 1, per_page: 20, total: data.length }, counts: dealCounts(data) } });
    }
    if (path === `deals/${deal.id}`) return isGone ? notFound() : answer(current);
    if (path === `deals/${otherDeal.id}`) return answer(otherDeal);
    if (path === `contacts/${contact.id}`) return action ? notFound() : answer({ ...contact, hold: { until, broker_name: broker } });
    if (path === `contacts/${other.id}`) return answer(other);
    if (path === "contacts") return answer(action ? [other] : [contact, other], 2);
    return answer([]);
  });
}

const loadedAt = (page: Page) => page.evaluate(() => performance.timeOrigin);

async function visit(page: Page, path: string, width: number) {
  const questions: string[] = [];
  page.on("dialog", (dialog) => {
    questions.push(dialog.type());
    void dialog.dismiss();
  });
  await open(page, path, width, "light");
  return { questions, before: await loadedAt(page) };
}

async function expectForgotten(page: Page, before: number) {
  await expect(async () => expect(await loadedAt(page)).not.toBe(before)).toPass({ timeout: 8_000 });
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
  await expect(async () => expect(await page.content()).not.toContain(customer.name)).toPass({ timeout: 8_000 });
}

async function start(page: Page, action: Action) {
  if (action === "lose") {
    await page.getByRole("button", { name: "Mover para" }).click();
    await moveToLost(page);
  } else await page.getByRole("button", { name: action === "close" ? "Fechar negócio" : /^Liberar/ }).click();
}

async function moveToLost(page: Page) {
  const sheet = page.getByRole("dialog");
  await sheet.getByRole("radio", { name: "Perdido" }).click();
  await sheet.getByRole("button", { name: "Mover" }).click();
}

async function confirm(page: Page, action: Action) {
  const sheet = page.getByRole("dialog");
  if (action === "release") {
    await page.getByRole("alertdialog", { name: /^Liberar o negócio/ }).getByRole("button", { name: "Liberar" }).click();
  } else if (action === "lose") {
    await sheet.getByRole("radio", { name: "Outro" }).click();
    await sheet.getByRole("textbox").fill("Motivo inventado");
    await sheet.getByRole("button", { name: "Marcar como perdido" }).click();
  } else {
    await sheet.getByLabel("Honorários em %").fill("3");
    await sheet.getByRole("button", { name: "Fechar negócio" }).click();
  }
}

async function end(page: Page, action: Action) {
  await start(page, action);
  await confirm(page, action);
}

async function describe(page: Page) {
  await page.getByRole("region", { name: "Descrição" }).getByRole("button", { name: "Adicionar" }).click();
  await page.getByLabel("Descrição").last().click();
  await page.keyboard.type("Texto que ainda não foi salvo");
}

const dealPath = `/negocios/${deal.id}`;

for (const width of [360, 1280]) {
  for (const action of ["lose", "close", "release"] as const) {
    for (const dealLeaves of [true, false]) {
      test(`${action} replaces the page and closes the customer in another tab, ${dealLeaves ? "with" : "without"} the deal, at ${width}px`, async ({ page, context }) => {
        await serveLeaving(context, { dealLeaves });
        const tab = await context.newPage();
        const shown = await visit(tab, `/clientes/${contact.id}`, width);
        await expect(tab.getByRole("heading", { level: 1, name: customer.name })).toBeVisible();
        const untouched = await context.newPage();
        const kept = await visit(untouched, `/clientes/${other.id}`, width);
        await expect(untouched.getByRole("heading", { level: 1, name: other.name })).toBeVisible();

        await page.bringToFront();
        const { questions, before } = await visit(page, "/negocios", width);
        await page.getByRole("link", { name: customer.name }).filter({ visible: true }).click();
        await expect(page).toHaveURL(dealPath);
        await end(page, action);
        await expect(page.getByText(`${done[action]} O cliente foi entregue ao corretor.`)).toBeVisible();
        await expect(page).toHaveURL(dealLeaves && action !== "close" ? "/negocios" : dealPath);
        await expectForgotten(page, before);
        await expectForgotten(tab, shown.before);
        await expect(tab.getByRole("heading", { level: 1, name: "Não encontramos este cliente" })).toBeVisible();
        expect(await loadedAt(untouched)).toBe(kept.before);
        await page.goBack();
        await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
        expect(await page.content()).not.toContain(customer.name);
        expect([...questions, ...shown.questions]).toEqual([]);
      });
    }

    for (const left of ["the sheet", "the page"]) {
      if (action === "release" && left === "the sheet") continue;
      test(`${action} answered after leaving ${left} still says it and forgets the customer at ${width}px`, async ({ page, context }) => {
        const { promise: answered, resolve: release } = Promise.withResolvers<void>();
        await serveLeaving(context, { answered });
        const { questions, before } = await visit(page, "/negocios", width);
        await page.getByRole("link", { name: customer.name }).filter({ visible: true }).click();
        await end(page, action);
        if (action !== "release") {
          await page.keyboard.press("Escape");
          await page.getByRole("button", { name: "Descartar" }).click();
          await expect(page.getByRole("dialog")).toHaveCount(0);
        }
        if (left === "the page") {
          await page.getByRole("navigation", { name: "Principal" }).getByRole("link", { name: "Início" }).click();
          await expect(page).toHaveURL("/");
        }
        release();
        await expect(page.getByText(done[action])).toBeVisible();
        await expectForgotten(page, before);
        expect(questions).toEqual([]);
      });
    }

    if (action !== "release") {
      for (const answer of ["done", "not found"]) {
        test(`${action} answered "${answer}" with the page left behind leaves no sheet on the way back at ${width}px`, async ({ page, context }) => {
          await serveLeaving(context);
          const answered = Promise.withResolvers<void>();
          await context.route(`**/api/deals/${deal.id}/${action}`, async (route) => {
            await answered.promise;
            if (answer === "done") return route.fallback();
            return route.fulfill({ status: 404, json: { error: { code: "not_found", field: null, message: "Não encontrado" } } });
          });
          const { before } = await visit(page, dealPath, width);
          await end(page, action);
          await page.evaluate(() => (window as unknown as { next: { router: { push: (url: string) => void } } }).next.router.push("/configuracoes/perfil"));
          await expect(page).toHaveURL(/perfil$/);
          answered.resolve();
          await expectForgotten(page, before);
          await expect(page.getByText(/não foi salvo|pode (não )?ter sido salvo/)).toHaveCount(0);
          await page.goBack();
          await expect(page).toHaveURL(dealPath);
          await expect(page.getByRole("heading", { level: 1 }).filter({ visible: true })).toBeVisible();
          await expect(page.getByRole("dialog").filter({ visible: true })).toHaveCount(0);
        });
      }
    }

    test(`${action} says that a new customer typed on a page left behind was lost, at ${width}px`, async ({ page, context }) => {
      await serveLeaving(context);
      const { questions, before } = await visit(page, "/clientes?novo=1", width);
      await page.getByRole("dialog", { name: "Novo cliente" }).getByLabel("Nome").fill("Leo Inventado");
      await page.evaluate((url) => (window as unknown as { next: { router: { push: (url: string) => void } } }).next.router.push(url), dealPath);
      await expect(page).toHaveURL(dealPath);
      await end(page, action);
      await expect(page.getByText(new RegExp(`^${done[action]}.*O que você digitou não foi salvo\\.$`))).toBeVisible();
      await expectForgotten(page, before);
      expect(questions).toEqual([]);
    });

    test(`${action} asks about a description being written, and the browser does not, at ${width}px`, async ({ page, context }) => {
      await serveLeaving(context);
      const { questions, before } = await visit(page, dealPath, width);
      await describe(page);
      await start(page, action);
      await page.getByRole("alertdialog", { name: "Descartar o que você digitou?" }).getByRole("button", { name: "Descartar" }).click();
      await confirm(page, action);
      await expect.soft(page.getByText(done[action])).toBeVisible();
      expect.soft(questions).toEqual([]);
      await expectForgotten(page, before);
    });

    test(`${action} goes back to the description being written, at ${width}px`, async ({ page, context }) => {
      await serveLeaving(context);
      await visit(page, dealPath, width);
      await describe(page);
      await start(page, action);
      const question = page.getByRole("alertdialog", { name: "Descartar o que você digitou?" });
      await expect(question).toBeInViewport({ ratio: 1 });
      await expect(page.getByRole("dialog")).toHaveCount(0);
      await expectAccessible(page, width);
      await question.getByRole("button", { name: "Continuar editando" }).click();
      await expect(question).toHaveCount(0);
      const text = page.getByRole("region", { name: "Descrição" }).getByRole("textbox");
      await expect(text).toHaveValue("Texto que ainda não foi salvo");
      await expect(text).toBeFocused();
    });
  }

  test(`a description typed while the deal is released does not hold the page at ${width}px`, async ({ page, context }) => {
    const { promise: answered, resolve: release } = Promise.withResolvers<void>();
    await serveLeaving(context, { answered });
    const { questions, before } = await visit(page, dealPath, width);
    await end(page, "release");
    await describe(page);
    release();
    await expect.soft(page.getByText(/^Negócio liberado\..*Confira antes de repetir\.$/)).toBeVisible();
    expect.soft(questions).toEqual([]);
    await expectForgotten(page, before);
  });

  test(`losing from the board forgets the customer at ${width}px`, async ({ page, context }) => {
    await serveLeaving(context);
    const { questions, before } = await visit(page, "/negocios", width);
    await page.getByRole("button", { name: `Mover negócio de ${customer.name}` }).click();
    await moveToLost(page);
    await confirm(page, "lose");
    await expect(page.getByText(done.lose)).toBeVisible();
    await expectForgotten(page, before);
    expect(questions).toEqual([]);
  });

  test(`a text being written where nobody who left was shown stays at ${width}px`, async ({ page, context }) => {
    await serveLeaving(context);
    const tab = await context.newPage();
    const { questions, before } = await visit(tab, `/negocios/${otherDeal.id}`, width);
    await describe(tab);
    await page.bringToFront();
    await visit(page, dealPath, width);
    await end(page, "release");
    await expect(page).toHaveURL("/negocios");
    await expect(page.getByText(done.release)).toBeVisible();
    await page.waitForTimeout(1_000);
    expect(await loadedAt(tab)).toBe(before);
    await expect(tab.getByRole("region", { name: "Descrição" }).getByRole("textbox")).toHaveValue("Texto que ainda não foi salvo");
    expect(questions).toEqual([]);
  });

  for (const place of ["the list", "a hidden record", "a record being edited", "the board", "the deal", "a description being written"]) {
    test(`${place} in another tab forgets who left at ${width}px`, async ({ page, context }) => {
      await serveLeaving(context);
      const paths: Record<string, string> = { "the list": "/clientes", "the board": "/negocios", "the deal": dealPath, "a description being written": dealPath };
      const tab = await context.newPage();
      const { questions, before } = await visit(tab, paths[place] ?? `/clientes/${contact.id}`, width);
      await expect(tab.getByText(customer.name).filter({ visible: true }).first()).toBeVisible();
      if (place === "a hidden record") {
        await tab.getByRole("main").getByRole("link", { name: "Clientes", exact: true }).click();
        await expect(tab).toHaveURL("/clientes");
      }
      if (place === "a record being edited") {
        await tab.getByRole("button", { name: "Editar Sobre a pessoa" }).click();
        await tab.getByLabel("Profissão (opcional)").fill("Arquiteta");
      }
      if (place === "a description being written") await describe(tab);
      await page.bringToFront();
      await visit(page, dealPath, width);
      await end(page, "release");
      await expect(page).toHaveURL("/negocios");
      await expectForgotten(tab, before);
      await expect(tab.getByText("O que você estava digitando ou enviando pode não ter sido salvo. Confira antes de repetir.")).toHaveCount(place.includes("being") ? 1 : 0);
      expect(questions).toEqual([]);
    });
  }
}
