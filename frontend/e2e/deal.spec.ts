import type { Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { dealCounts } from "./deal-counts";
import { expectAccessible } from "./axe";
import { expectColumnsFit } from "./large-text";
import { asAgency, expect, owner, successStatus, test } from "./test";
import { openContactRows } from "./record-rows";

test.beforeEach(({ context }) => openContactRows(context));

type Schemas = components["schemas"];

const longName = "Bia Inventada de Sobrenome Bastante Comprido Para Caber";
const id = "0193e0a0-0000-7000-8000-0000000000d1";
const address = `/negocios/${id}`;
const vip = { id: "vip", name: "VIP", color: "blue", contacts: 0, deals: 1 };
const stages = [
  { id: "novo", name: "Novo", kind: "new" },
  { id: "documentacao", name: "Documentação", kind: "documentation" },
  { id: "fechado", name: "Fechado", kind: "closed" },
  { id: "perdido", name: "Perdido", kind: "lost" },
];
const party = (contact_id: string, name: string, role: Schemas["PartyRoleDto"], is_main = false) => ({
  contact_id,
  name,
  role,
  is_main,
  whatsapp: "+5562999990000",
});
const openDeal: Schemas["DealDto"] = {
  id,
  version: 1,
  stage_id: "documentacao",
  property_title: "Apartamento Exemplo no Residencial Inventado com Nome Comprido",
  development: "Residencial Inventado",
  floor_plan: "Planta 3 quartos",
  property_use: "residential",
  property_type: "Apartamento",
  value_cents: 35_000_000,
  fee: { typed: "percentage", percentage: "2.6000", amount_cents: 910_000 },
  contract_url: "https://exemplo.com/contrato",
  description: "Prefere andar alto.\nTem um cachorro.",
  due_on: "2026-12-01",
  assignees: [{ id: "ana", name: "Ana Exemplo" }],
  labels: [vip],
  erasure_request_ids: [],
  is_link_unavailable: false,
  leads: [
    {
      id: "interesse",
      version: 1,
      contact_id: "bia",
      deal_id: id,
      intent: "buy",
      source: "site",
      campaign: "Campanha de verão",
      utm_source: "rede-social",
      down_payment_cents: 5_000_000,
      message: "Quero visitar no sábado.",
      received_at: "2026-12-01T15:00:00Z",
    },
  ],
  missing: { deal: ["property_title"], contacts: [{ contact_id: "bia", name: longName, fields: ["document", "rg", "address"] }] },
  parties: [party("bia", longName, "buyer", true), party("caio", "Caio Teste", "seller")],
  is_late: true,
  stopped_days: 9,
  created_at: "2026-12-01T15:00:00Z",
  possible_duplicate: false,
  updated_at: "2026-12-01T15:00:00Z",
};
const history = {
  id: "mudanca",
  type: "history",
  author: "Ana Exemplo",
  occurred_at: "2026-12-01T15:00:00Z",
  deal: null,
  change: { kind: "stage_changed", from: "Novo", to: "Documentação" },
};
const file = {
  id: "arquivo",
  kind: "contract",
  file_name: "contrato-de-compra-e-venda-assinado.pdf",
  content_type: "application/pdf",
  size_bytes: 1_572_864,
  created_at: "2026-12-01T15:00:00Z",
  contact_id: "bia",
  deal_id: id,
};

async function serve(page: Page, start: Partial<Schemas["DealDto"]> = {}) {
  const uploads: string[] = [];
  let deal = { ...openDeal, ...start };
  let items = ["Matrícula", "Certidão negativa de débitos municipais"].map((text, index) => ({
    id: `item-${index}`,
    text,
    done: index === 0,
    version: 1,
  }));
  const entries: unknown[] = [history];
  await page.route("**/api/**", async (route) => {
    const request = route.request();
    const url = new URL(request.url());
    const path = url.pathname.replace("/api/", "");
    const method = request.method();
    const list = (data: unknown[]) =>
      route.fulfill({ json: { data, meta: { page: 1, per_page: 20, total: data.length } } });
    if (path === "me") return route.fallback();
    if (path === `deals/${id}`) {
      if (method === "GET") return route.fulfill({ json: { data: deal } });
      const change = request.postDataJSON();
      delete change.fee;
      deal = { ...deal, ...change, parties: deal.parties, version: deal.version + 1 };
      return route.fulfill({ json: { data: { id, version: deal.version, stage_id: deal.stage_id } } });
    }
    if (path === `deals/${id}/timeline`) return list(entries);
    if (path === "activities") {
      entries.unshift({ ...request.postDataJSON(), id: "comentario", type: "record", version: 1, author: "Ana Exemplo", can_edit: true });
      return route.fulfill({ status: 201, json: { data: {} } });
    }
    if (path === `deals/${id}/checklist`) {
      if (method === "GET") return route.fulfill({ json: { data: items } });
      const item = { id: `novo-${items.length}`, done: false, version: 1, ...request.postDataJSON() };
      items = [...items, item];
      return route.fulfill({ status: 201, json: { data: item } });
    }
    if (path.startsWith(`deals/${id}/checklist/`)) {
      const { position, ...change } = request.postDataJSON();
      const current = items.find((item) => path.endsWith(item.id));
      if (!current) return route.fulfill({ status: 404, json: {} });
      const item = { ...current, ...change };
      items = items.filter((other) => other !== current);
      items.splice(position - 1, 0, item);
      return route.fulfill({ json: { data: item } });
    }
    if (path === "stages") return route.fulfill({ json: { data: stages } });
    if (path === "labels") return route.fulfill({ json: { data: [vip] } });
    if (path === "contact-documents") {
      if (method === "POST") uploads.push(url.search);
      return route.fulfill({ status: successStatus(request), json: { data: method === "POST" ? file : [file] } });
    }
    if (path === "follow-ups" || path === "contacts") return list([]);
    if (path === "deals") return route.fulfill({ json: { data: [], meta: { page: 1, per_page: 20, total: 0 }, counts: dealCounts([]) } });
    if (path === "members") {
      return list([{ id: "ana", name: "Ana Exemplo", email: null, role: "owner", finance_granted: false, is_current_user: true }]);
    }
    return route.fulfill({ status: 404, json: { error: { code: "not_found", message: "Não encontrado" } } });
  });
  return { uploads };
}

async function open(page: Page, width: number, colorScheme: "light" | "dark" = "light", path = address) {
  await page.setViewportSize({ width, height: 800 });
  await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
  await page.goto(path);
}

const region = (page: Page, name: string) => page.getByRole("region", { name, exact: true });

for (const width of [1280, 1440]) {
  test(`the wider side column leaves the values and the history whole at ${width}px`, async ({ page }) => {
    await serve(page);
    await open(page, width);
    await expect(region(page, "Arquivos").getByText("1,5 MB")).toBeVisible();
    await expect(region(page, "Comentários e histórico").getByText("Etapa: Novo → Documentação")).toBeVisible();
    await expectColumnsFit(page);
  });
}

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`the open card has no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await serve(page);
      await open(page, width, colorScheme);
      await expect(region(page, "Arquivos").getByText("1,5 MB")).toBeVisible();
      await expect(region(page, "Comentários e histórico").getByText("Etapa: Novo → Documentação")).toBeVisible();
      await page.getByRole("button", { name: "Dados da campanha" }).click();
      if (width === 360) await page.getByRole("button", { name: "Opções de Matrícula" }).click();
      await expectAccessible(page, width);
      await page.getByRole("button", { name: "Editar Matrícula" }).click();
      await page.getByRole("button", { name: "Editar Descrição" }).click();
      await expectAccessible(page, width);
    });

    test(`its sheets have no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      test.slow();
      await serve(page);
      await open(page, width, colorScheme);
      await page.getByRole("button", { name: `Mais ações de ${longName}` }).click();
      for (const name of [
        "Editar etiquetas do negócio",
        "Editar Responsáveis e data",
        "Editar Imóvel e valores",
        "Adicionar participante",
        `Alterar papel de ${longName}`,
        /^Editar interesse recebido/,
        "Editar link do contrato",
        "Mover para",
      ]) {
        const button = page.getByRole("button", { name });
        await button.click();
        const dialog = page.getByRole("dialog");
        await expect(dialog).toBeVisible();
        await expectAccessible(page, width);
        await dialog.getByRole("button", { name: "Cancelar" }).click();
        await expect(dialog).toBeHidden();
        await expect(button).toBeFocused();
      }
    });

    test(`closed and missing have no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await serve(page, { stage_id: "fechado", closed_on: "2026-12-20", days_to_close: 84, missing: null, is_late: false, stopped_days: null });
      await open(page, width, colorScheme);
      await expect(page.getByText(/^Negócio fechado em 20\/12\/2026/)).toBeVisible();
      await expect(page.getByRole("button", { name: "Editar Imóvel e valores" })).toHaveCount(0);
      await expectAccessible(page, width);
      await page.goto("/negocios/nao-existe");
      await expect(page.getByRole("heading", { level: 1, name: "Não encontramos este negócio" })).toBeVisible();
      await expectAccessible(page, width);
    });
  }
}

test("a comment, an item and a section are saved by keyboard on the phone", async ({ page }) => {
  await serve(page);
  await open(page, 360);
  await page.getByRole("combobox", { name: "Ir para" }).selectOption("Checklist");
  await page.getByRole("button", { name: "Ir para a seção" }).press("Enter");
  await expect(page.getByRole("heading", { name: "Checklist" })).toBeFocused();
  await page.getByLabel("Novo item").fill("Laudo");
  await page.getByLabel("Novo item").press("Enter");
  await expect(page.getByRole("checkbox", { name: "Laudo" })).toBeVisible();
  await expect(page.getByLabel("Novo item")).toBeFocused();

  await page.getByRole("button", { name: "Opções de Laudo" }).press("Enter");
  const up = page.getByRole("button", { name: "Subir Laudo" });
  await up.press("Enter");
  await expect(page.getByText("Laudo, posição 2 de 3.")).toBeAttached();
  await expect(up).toBeFocused();
  await up.press("Enter");
  await expect(page.getByText("Laudo, posição 1 de 3.")).toBeAttached();
  await expect(up).toBeFocused();

  await page.getByLabel("Escreva um comentário").fill("Cliente gostou.");
  await page.getByRole("button", { name: "Comentar" }).press("Enter");
  await expect(region(page, "Comentários e histórico").getByText("Cliente gostou.")).toBeVisible();

  const edit = page.getByRole("button", { name: "Editar Imóvel e valores" });
  await edit.press("Enter");
  await page.getByLabel("Título do imóvel (opcional)").fill("Casa Exemplo");
  await page.getByLabel("Título do imóvel (opcional)").press("Enter");
  await expect(region(page, "Imóvel e valores").getByText("Casa Exemplo")).toBeVisible();
  await expect(edit).toBeFocused();
});

test("a file goes to the participant that was chosen", async ({ page }) => {
  const { uploads } = await serve(page);
  await open(page, 1280);
  await page.getByRole("button", { name: "Enviar arquivo" }).press("Enter");
  await expect(page.getByLabel("De quem é?")).toBeFocused();
  await page.getByLabel("De quem é?").selectOption("Caio Teste");
  await page.getByLabel("Tipo do documento").selectOption("Contrato");
  const chooser = page.waitForEvent("filechooser");
  await page.getByRole("button", { name: "Escolher arquivo" }).press("Enter");
  await (await chooser).setFiles({ name: "contrato.pdf", mimeType: "application/pdf", buffer: Buffer.from("%PDF-1.7") });
  await expect(page.getByText("Arquivo enviado.")).toBeVisible();
  expect(uploads).toHaveLength(1);
  expect(Object.fromEntries(new URLSearchParams(uploads[0]))).toEqual({ deal_id: id, contact_id: "caio", kind: "contract" });
});

for (const isFound of [true, false]) {
  test(`a file ${isFound ? "opens in the new tab, which cannot reach this page" : "that fails closes the new tab and says so"}`, async ({ page, context }) => {
    await serve(page);
    const held = Promise.withResolvers<void>();
    const address = "https://arquivos.example/contrato.pdf?assinatura=inventada";
    await context.route("https://arquivos.example/**", (route) =>
      route.fulfill({ contentType: "text/html", body: "<!doctype html><title>Contrato</title><p>O arquivo inventado</p>" }),
    );
    await page.route("**/api/contact-documents/*/reveals", async (route) => {
      await held.promise;
      return isFound
        ? route.fulfill({ json: { data: { url: address } } })
        : route.fulfill({ status: 500, json: { error: { code: "internal", message: "Erro" } } });
    });
    await open(page, 360);
    const opened = page.waitForEvent("popup");
    await page.getByRole("button", { name: `Abrir ${file.file_name} (nova aba)` }).click();
    // The tab comes with the click, before the address: later the browser would block it.
    const tab = await opened;
    await expect(page.getByRole("button", { name: `Abrindo… ${file.file_name} (nova aba)` })).toBeVisible();
    held.resolve();
    if (isFound) {
      await expect(tab.getByText("O arquivo inventado")).toBeVisible();
      expect(tab.url()).toBe(address);
      expect(await tab.evaluate(() => window.opener)).toBeNull();
    } else {
      await expect(page.getByText("Não foi possível abrir o arquivo.")).toBeVisible();
      await expect.poll(() => tab.isClosed()).toBe(true);
    }
    await expect(page.getByRole("button", { name: `Abrir ${file.file_name} (nova aba)` })).toBeVisible();
  });
}

test("the link returns to the page of the deals as it was", async ({ page }) => {
  await serve(page);
  await open(page, 1280, "light", "/negocios?busca=bia");
  await expect(page.getByRole("heading", { level: 1, name: "Negócios" })).toBeVisible();
  await page.evaluate((path) => window.location.assign(path), address);
  await page.waitForURL(address);
  await expect(page.getByRole("heading", { level: 1, name: longName })).toBeVisible();
  await page.getByRole("main").getByRole("link", { name: "Negócios" }).click();
  await expect(page).toHaveURL("/negocios?busca=bia");
});

for (const width of [320, 1280]) {
  test(`before Documentação the card says what to ask of who buys at ${width} px`, async ({ page }) => {
    await serve(page, {
      stage_id: stages[0]?.id,
      missing: { deal: [], contacts: [{ contact_id: "bia", name: longName, fields: ["document", "rg", "address"] }] },
    });
    await open(page, width);
    const missing = region(page, "Falta para fechar");
    await expect(missing.getByText("Para fechar, você vai precisar do CPF, do RG e do endereço de quem compra.")).toBeVisible();
    await expect(missing.getByRole("button", { name: "Faltam 3 itens para fechar" })).toHaveAttribute("aria-expanded", "false");
    await expectAccessible(page, width);
  });
}

test("without the permissions there is no fee and no file", async ({ page }) => {
  await serve(page, { fee: undefined, contract_url: undefined });
  const permissions = ["customer:read", "customer:write"];
  await page.route("**/api/me", (route) =>
    route.fulfill({ json: { data: { ...owner, workspace: { ...owner.workspace, permissions } } } }),
  );
  const asked: string[] = [];
  page.on("request", (request) => asked.push(request.url()));
  await open(page, 1280);
  await expect(region(page, "Imóvel e valores").getByText("R$ 350.000,00")).toBeVisible();
  await expect(page.getByText("Peça a quem tem acesso aos documentos.")).toBeVisible();
  await expect(page.getByText(/honorários/i)).toHaveCount(0);
  await expect(region(page, "Arquivos")).toHaveCount(0);
  expect(asked.filter((url) => url.includes("contact-documents"))).toEqual([]);
});

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`in an agency, who only has the deal reads no data that is missing at ${width} px, ${colorScheme}`, async ({ page }) => {
      await serve(page, {
        parties: openDeal.parties.map((party) => ({ ...party, access: "deal" })),
        missing: { deal: [], contacts: [{ contact_id: "bia", name: longName, fields: ["restricted"] }] },
      });
      await asAgency(page);
      await open(page, width, colorScheme);
      const text = "Falta dado do cliente. Fale com quem o atende.";
      await expect(page.getByRole("region", { name: "Falta para fechar" }).getByText(text)).toBeVisible();
      await expect(page.locator('a[href^="/clientes/"]')).toHaveCount(0);
      await expectAccessible(page, width);
      await page.getByRole("button", { name: "Fechar negócio" }).click();
      const sheet = page.getByRole("dialog");
      await expect(sheet.getByText(text)).toBeVisible();
      await expect(sheet.getByLabel(/CPF|CNPJ|RG/)).toHaveCount(0);
      await expectAccessible(page, width);
    });

    test(`"Fechar negócio" leads to where who left the agency is removed at ${width} px, ${colorScheme}`, async ({ page }) => {
      const [first, second] = openDeal.parties;
      await serve(page, {
        parties: [first, { ...second, name: longName, role: "co_buyer", access: "deal", whatsapp: null, left_on: "2026-12-20" }],
        missing: { deal: [], contacts: [{ contact_id: second.contact_id, name: longName, fields: ["restricted"] }] },
      });
      await asAgency(page);
      await open(page, width, colorScheme);
      const title = page.getByRole("heading", { name: "Participantes", exact: true });
      await page.getByRole("region", { name: "Falta para fechar" }).getByRole("button", { name: "Ver participantes" }).click();
      await expect(title).toBeFocused();
      await expectAccessible(page, width);
      await page.getByRole("button", { name: "Fechar negócio" }).click();
      const sheet = page.getByRole("dialog");
      await sheet.getByLabel("Honorários em reais").fill("9100");
      await expectAccessible(page, width);
      await sheet.getByRole("button", { name: "Ver participantes" }).click();
      await page.getByRole("button", { name: "Descartar", exact: true }).click();
      await expect(sheet).toHaveCount(0);
      await expect(title).toBeFocused();
      await expect(title).toBeInViewport();
      await page.getByRole("button", { name: /^Mais ações de / }).last().press("Enter");
      await expect(page.getByRole("button", { name: /^Remover do negócio/ }).last()).toBeVisible();
      await expectAccessible(page, width);
    });

    test(`in an agency, giving the deal says that the record does not go at ${width} px, ${colorScheme}`, async ({ page }) => {
      await serve(page, { assignees: [] });
      await asAgency(page);
      const caio = { id: "caio", name: "Caio Teste de Sobrenome Bastante Comprido", email: null, role: "broker", finance_granted: false, is_current_user: false };
      await page.route("**/api/members?*", (route) => route.fulfill({ json: { data: [caio], meta: { page: 1, per_page: 100, total: 1 } } }));
      await open(page, width, colorScheme);
      await page.getByRole("button", { name: "Editar Responsáveis e data" }).click();
      const sheet = page.getByRole("dialog");
      await sheet.getByRole("checkbox", { name: caio.name }).click();
      await expect(sheet.getByText(/O cadastro completo não vai junto/)).toBeVisible();
      await expectAccessible(page, width);
    });
  }
}

test("the history keeps the focus of who uses the keyboard when it fails to bring more", async ({ page }) => {
  await serve(page);
  const entries = Array.from({ length: 21 }, (_, index) => ({
    ...history,
    id: `mudanca-${index}`,
    change: { ...history.change, from: `Etapa ${index}` },
  }));
  let fails = true;
  await page.route(`**/api/deals/${id}/timeline*`, (route) => {
    const current = Number(new URL(route.request().url()).searchParams.get("page") ?? 1);
    if (current === 2 && fails) return route.fulfill({ status: 404, json: {} });
    const data = entries.slice((current - 1) * 20, current * 20);
    return route.fulfill({ json: { data, meta: { page: current, per_page: 20, total: entries.length } } });
  });
  await open(page, 360);
  const block = region(page, "Comentários e histórico");
  await block.getByRole("button", { name: "Carregar mais" }).focus();
  await page.keyboard.press("Enter");
  const again = block.getByRole("alert").filter({ hasText: "Não foi possível carregar mais." }).getByRole("button");
  await expect(again).toBeFocused();
  await expectAccessible(page, 360);
  fails = false;
  await page.keyboard.press("Enter");
  await expect(block.getByRole("listitem").filter({ hasText: "Etapa 20 →" })).toBeFocused();
  await expect(again).toBeHidden();
});
