import type { Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { expectAccessible } from "./axe";
import { expect, financeBooks, owner, test } from "./test";
import { openRecordRows } from "./record-rows";

test.beforeEach(({ context }) => openRecordRows(context));

const missing = ["document", "creci", "photo", "address"];

async function open(page: Page, path: string, width: number, colorScheme: "light" | "dark" = "light") {
  await page.setViewportSize({ width, height: 800 });
  await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
  await page.goto(path);
  await expect(page.locator("h1")).toBeVisible();
}

const shot = (page: Page, file: string) =>
  process.env.SHOTS ? page.screenshot({ path: `${process.env.SHOTS}/${file}.png` }) : undefined;

const serveCharges = (page: Page, count: number) =>
  page.route("**/api/finance/charge-notices?*", (route) =>
    route.fulfill({
      json: {
        data: [],
        meta: { page: 1, per_page: 5, total: count },
        books: financeBooks.slice(0, 1).map(({ id, name }) => ({ book: { id, name }, count })),
      },
    }),
  );

test.beforeEach(({ page }) =>
  page.route("**/api/profile", (route) =>
    route.fulfill({ json: { data: { missing_publishing_items: missing, steps: [] } } }),
  ),
);

type Schemas = components["schemas"];

const uuid = (tail: string) => `0193e0a0-0000-7000-8000-0000000000${tail}`;
const at = "2026-12-01T15:00:00Z";
const bia: Schemas["ContactDto"] = {
  id: uuid("b1"),
  version: 1,
  contact_type: "person",
  name: "Bia Inventada",
  whatsapp: "+5562999990000",
  profiles: ["buyer"],
  labels: [],
  first_contact_on: "2026-12-01",
  legal_basis: "pre_contract",
};
const stages: Schemas["StageDto"][] = [
  { id: uuid("f1"), kind: "new", name: "Novo" },
  { id: uuid("f2"), kind: "closed", name: "Fechado" },
  { id: uuid("f3"), kind: "lost", name: "Perdido" },
];
const ofBoth = {
  id: uuid("d1"),
  version: 1,
  stage_id: uuid("f1"),
  labels: [],
  assignees: [{ id: owner.id, name: owner.name }],
  is_late: false,
  possible_duplicate: false,
  updated_at: at,
};
const card: Schemas["DealCardDto"] = {
  ...ofBoth,
  customer: { contact_id: bia.id, name: bia.name },
  checklist: { done: 0, total: 0 },
  has_removed_floor_plan: false,
};
const deal: Schemas["DealDto"] = {
  ...ofBoth,
  created_at: at,
  erasure_request_ids: [],
  is_link_unavailable: false,
  leads: [],
  parties: [{ contact_id: bia.id, name: bia.name, role: "buyer", is_main: true, whatsapp: bia.whatsapp }],
};

// Nobody is registered until the deal is saved.
async function serveFirstDeal(page: Page) {
  const sent: unknown[] = [];
  await page.route(/\/api\/(contacts|deals|stages)(\/|\?|$)/, (route) => {
    const request = route.request();
    const path = new URL(request.url()).pathname.replace("/api/", "");
    const isSaved = sent.length > 0;
    const list = (data: unknown[]) => route.fulfill({ json: { data, meta: { page: 1, per_page: 20, total: data.length }, counts: { open: data.length, closed: 0 } } });
    if (path === "deals" && request.method() === "POST") {
      sent.push(request.postDataJSON());
      return route.fulfill({ status: 201, json: { data: { id: deal.id, version: 1, stage_id: deal.stage_id } } });
    }
    if (path === "stages") return route.fulfill({ json: { data: stages } });
    if (path === "deals/board") {
      return route.fulfill({
        json: { data: stages.map((stage, index) => ({ stage, total: isSaved && index === 0 ? 1 : 0, deals: isSaved && index === 0 ? [card] : [] })) },
      });
    }
    if (path === `deals/${deal.id}`) return route.fulfill({ json: { data: deal } });
    if (path === "contacts") return list(isSaved ? [bia] : []);
    if (path === "deals") return list(isSaved ? [card] : []);
    return list([]);
  });
  return sent;
}

for (const width of [360, 1280]) {
  test(`the first deal opens by itself, going back leads to the board, and the second one looks for the person, at ${width}`, async ({ page }) => {
    const sent = await serveFirstDeal(page);
    await open(page, "/", width);
    await page.getByRole("link", { name: "Cadastrar cliente e negócio" }).click();
    const sheet = page.getByRole("dialog", { name: "Novo negócio" });
    await sheet.getByLabel("Nome").fill(bia.name);
    await sheet.getByLabel("WhatsApp").fill("62999990000");
    await sheet.getByRole("radio", { name: "Comprar" }).click();
    await sheet.getByRole("button", { name: "Salvar" }).click();

    await expect(page).toHaveURL(`/negocios/${deal.id}`);
    await expect(page.getByRole("heading", { level: 1, name: bia.name })).toBeVisible();
    await expect(page.getByText("Negócio criado.")).toBeVisible();
    await expect(page.getByRole("button", { name: "Abrir negócio" })).toHaveCount(0);
    await page.getByRole("button", { name: "Novo follow-up" }).filter({ visible: true }).first().click();
    const followUp = page.getByRole("dialog", { name: "Novo follow-up" });
    await expect(followUp.getByText(bia.name)).toBeVisible();
    await expect(followUp.getByRole("searchbox")).toHaveCount(0);
    await followUp.getByRole("button", { name: "Cancelar" }).click();
    await expect(followUp).toHaveCount(0);

    await page.goBack();
    await expect(page).toHaveURL("/negocios");
    await expect(page.getByRole("region", { name: "Novo", exact: true }).getByRole("link", { name: bia.name })).toBeVisible();
    await expect(sheet).toHaveCount(0);

    await page.getByRole("button", { name: "Novo negócio" }).filter({ visible: true }).first().click();
    await expect(sheet.getByLabel("Nome", { exact: true })).toHaveCount(0);
    await sheet.getByRole("searchbox").fill("Bia");
    await expect(sheet.getByRole("button", { name: /^Bia Inventada/ })).toBeVisible();
    expect(sent).toHaveLength(1);
  });

  for (const colorScheme of ["light", "dark"] as const) {
    const at = `${width}-${colorScheme}`;

    test(`a new account starts with one step, at ${at}`, async ({ page }) => {
      await open(page, "/", width, colorScheme);
      const start = page.getByRole("region", { name: "Comece pelo primeiro cliente" });
      await expect(start.getByRole("link")).toHaveText(["Cadastrar cliente e negócio", "Criar livro", "Complete seu perfil quando puder"]);
      await expect(page.getByText("Tudo em dia. Nada para hoje.")).toHaveCount(0);
      await expectAccessible(page, width);
      await shot(page, `inicio-${at}`);

      await start.getByRole("link", { name: "Cadastrar cliente e negócio" }).click();
      const sheet = page.getByRole("dialog", { name: "Novo negócio" });
      await expect(sheet.getByLabel("Nome")).toBeVisible();
      await expect(sheet.getByRole("searchbox")).toHaveCount(0);
      await expectAccessible(page, width);
      await shot(page, `novo-negocio-${at}`);
    });

    test(`with the properties turned on, a new account finds them below the first customer, at ${at}`, async ({ page }) => {
      const permissions = [...(owner.workspace?.permissions ?? []), "property:read", "property:write"];
      const user = { ...owner, properties_enabled: true, can_register_properties: true, workspace: { ...owner.workspace, permissions } };
      await page.route("**/api/me", (route) => route.fulfill({ json: { data: user } }));
      await page.route(/\/api\/properties(\/[a-z-]*notices)?\?/, (route) =>
        route.fulfill({ json: { data: [], meta: { page: 1, per_page: 20, total: 0 } } }),
      );
      await open(page, "/", width, colorScheme);
      const start = page.getByRole("region", { name: "Comece pelo primeiro cliente" });
      await expect(start.getByRole("link")).toHaveText([
        "Cadastrar cliente e negócio",
        "Cadastrar imóvel",
        "Criar livro",
        "Complete seu perfil quando puder",
      ]);
      await expect(page.getByRole("region", { name: "Próximos passos" })).toHaveCount(0);
      await expectAccessible(page, width);
      await start.getByRole("link", { name: "Cadastrar imóvel" }).click();
      await expect(page.getByRole("dialog", { name: "Cadastrar imóvel" })).toBeVisible();
    });

    test(`after the first customer it goes on with what is missing, at ${at}`, async ({ page }) => {
      const permissions = [...(owner.workspace?.permissions ?? []), "property:read", "property:write"];
      const user = { ...owner, properties_enabled: true, can_register_properties: true, developments_enabled: true, workspace: { ...owner.workspace, permissions } };
      await page.route("**/api/me", (route) => route.fulfill({ json: { data: user } }));
      await page.route("**/api/contacts?*", (route) =>
        route.fulfill({ json: { data: [], meta: { page: 1, per_page: 1, total: 1 } } }),
      );
      let [properties, deals, entries] = [0, 0, 0];
      const listOf = (total: number) => ({ json: { data: [], meta: { page: 1, per_page: 1, total } } });
      // The other reading of the deals is of the stopped ones.
      await page.route("**/api/deals?per_page=1", (route) => route.fulfill(listOf(deals)));
      await page.route("**/api/finance/books/*/entries?per_page=1", (route) => route.fulfill(listOf(entries)));
      await page.route(/\/api\/(properties|developments)(\/[a-z-]*notices)?\?/, (route) => {
        const { pathname, searchParams } = new URL(route.request().url());
        const total = pathname === "/api/properties" && !searchParams.has("arrival") ? properties : 0;
        return route.fulfill({ json: { data: [], meta: { page: 1, per_page: 20, total } } });
      });
      await open(page, "/", width, colorScheme);
      const steps = page.getByRole("region", { name: "Próximos passos" });
      await expect(steps.getByRole("link")).toHaveText(["Novo negócio", "Cadastrar imóvel", "Cadastrar empreendimento", "Criar livro"]);
      await expect(page.getByRole("region", { name: "Comece pelo primeiro cliente" })).toHaveCount(0);
      await expect(page.getByRole("main").getByRole("region").last()).toHaveAccessibleName("Próximos passos");
      await expectAccessible(page, width);
      await shot(page, `proximos-passos-${at}`);

      // The book is there, and empty.
      [properties, deals] = [1, 1];
      await serveCharges(page, 0);
      await page.reload();
      await expect(steps.getByRole("link")).toHaveText(["Novo lançamento"]);
      await expectAccessible(page, width);

      // With an entry in it, nothing is left to say.
      entries = 1;
      await page.reload();
      await expect(page.getByText("Nenhum follow-up marcado. Anote a próxima conversa e ela aparece aqui no dia.")).toBeVisible();
      await expect(steps).toHaveCount(0);
    });

    test(`the next steps wait for the blocks of the day, at ${at}`, async ({ page }) => {
      await page.route("**/api/contacts?*", (route) =>
        route.fulfill({ json: { data: [], meta: { page: 1, per_page: 1, total: 1 } } }),
      );
      let release = () => {};
      const held = new Promise<void>((resolve) => (release = resolve));
      await page.route("**/api/deals?*", async (route) => {
        await held;
        await route.fallback();
      });
      await open(page, "/", width, colorScheme);
      const steps = page.getByRole("region", { name: "Próximos passos" });
      // In the page and out of sight: what comes above would push it.
      await expect(page.getByRole("link", { name: "Criar livro", includeHidden: true })).toHaveCount(1);
      await expect(page.getByText("Nenhum follow-up marcado. Anote a próxima conversa e ela aparece aqui no dia.")).toBeVisible();
      await expect(steps).toHaveCount(0);
      release();
      await expect(steps.getByRole("link")).toHaveText(["Novo negócio", "Criar livro"]);
    });

    test(`registering is always offered in the search, at ${at}`, async ({ page }) => {
      await page.route("**/api/contacts?*", (route) =>
        route.fulfill({ json: { data: [], meta: { page: 1, per_page: 5, total: 7 } } }),
      );
      await open(page, "/negocios?novo=1", width, colorScheme);
      const sheet = page.getByRole("dialog", { name: "Novo negócio" });
      const register = sheet.getByRole("button", { name: "Cadastrar novo cliente" });
      await expect(register).toBeVisible();
      await sheet.getByRole("searchbox").fill("Maria Souza");
      await expect(sheet.getByText("Nenhum cliente encontrado.")).toBeVisible();
      await expectAccessible(page, width);
      await shot(page, `busca-${at}`);
      await register.click();
      await expect(sheet.getByLabel("Nome")).toHaveValue("Maria Souza");
      await expect(sheet.getByLabel("WhatsApp")).toBeFocused();
    });

    test(`the agenda leads to the first customer, at ${at}`, async ({ page }) => {
      await open(page, "/agenda?ver=follow-ups", width, colorScheme);
      await expect(page.getByRole("link", { name: "Cadastrar cliente" })).toHaveAttribute("href", "/clientes?novo=1");
      await expectAccessible(page, width);
      await shot(page, `agenda-${at}`);

      await page.getByRole("button", { name: "Novo follow-up" }).click();
      const sheet = page.getByRole("dialog", { name: "Novo follow-up" });
      await sheet.getByRole("searchbox").fill("Maria Souza");
      await expect(sheet.getByRole("link", { name: /^Cadastre em Clientes antes\./ })).toBeVisible();
      await expectAccessible(page, width);
      await shot(page, `follow-up-${at}`);
    });
  }
}

for (const width of [320, 360]) {
  for (const count of [0, 3, 12, 99]) {
    test(`the counters fit at ${width}px with ${count} charges`, async ({ page }) => {
      await serveCharges(page, count);
      await open(page, "/financeiro/componentes", width);
      const tabs = page.getByRole("navigation", { name: "Financeiro" });
      const bar = page.getByRole("navigation", { name: "Principal" });
      if (count > 0) await expect(tabs.getByRole("link", { name: `, ${count} para ver` })).toBeVisible();
      const link = bar.getByRole("link", { name: "Financeiro" });
      if (count > 0) await expect(link).toHaveAccessibleName(new RegExp(`^Financeiro ?, ${count} para ver$`));
      for (const nav of [tabs, bar]) {
        expect(await nav.evaluate((element) => element.scrollWidth <= element.clientWidth)).toBe(true);
      }
      const root = page.locator("html");
      // The charts take their width after the first drawing.
      await expect.poll(() => root.evaluate((element) => element.scrollWidth <= element.clientWidth)).toBe(true);
      for (const item of await bar.getByRole("link").all()) {
        expect(await item.evaluate((element) => element.scrollWidth <= element.clientWidth)).toBe(true);
      }
      await shot(page, `contadores-${width}-${count}`);
    });
  }
}
