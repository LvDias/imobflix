import type { Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { dealCounts } from "./deal-counts";
import { expectAccessible } from "./axe";
import { clickLeavingTheField } from "./click-leaving-the-field";
import { expect, test } from "./test";
import { openRecordRows } from "./record-rows";

test.beforeEach(({ context }) => openRecordRows(context));

type Schemas = components["schemas"];

const uuid = (end: string) => `0193e0a0-0000-7000-8000-${end.padStart(12, "0")}`;
const id = uuid("d1");
const bia = { contact_id: uuid("b1"), name: "Bia Inventada de Sobrenome Bastante Comprido Para Caber" };
const caio = { contact_id: uuid("b2"), name: "Caio Teste" };
const stages: Schemas["StageDto"][] = [
  { id: uuid("f1"), kind: "new", name: "Novo" },
  { id: uuid("f2"), kind: "documentation", name: "Documentação" },
  { id: uuid("f3"), kind: "closed", name: "Fechado" },
  { id: uuid("f4"), kind: "lost", name: "Perdido" },
];
const [novo, documentation, closed, lost] = stages.map((stage) => stage.id) as [string, string, string, string];
const openDeal: Schemas["DealDto"] = {
  id,
  version: 1,
  stage_id: documentation,
  property_title: "Apartamento Exemplo no Residencial Inventado",
  value_cents: 35_000_000,
  fee: null,
  assignees: [],
  labels: [],
  is_link_unavailable: false,
  leads: [],
  erasure_request_ids: [],
  missing: {
    deal: ["fee"],
    contacts: [
      { ...bia, fields: ["document", "rg", "address"] },
      { ...caio, fields: ["rg"] },
    ],
  },
  parties: [
    { ...bia, role: "buyer", whatsapp: "+5562999990000", is_main: true },
    { ...caio, role: "co_buyer", whatsapp: "+5562999990001", is_main: false },
  ],
  is_late: false,
  possible_duplicate: false,
  created_at: "2026-12-01T15:00:00Z",
  updated_at: "2026-12-01T15:00:00Z",
};

async function serve(page: Page, start: Partial<Schemas["DealDto"]> = {}) {
  let deal: Schemas["DealDto"] = { ...openDeal, ...start };
  const sent: { path: string; body: Record<string, unknown> }[] = [];
  const card = (): Schemas["DealCardDto"] => ({
    ...deal,
    customer: bia,
    checklist: { done: 0, total: 0 },
    has_removed_floor_plan: false,
  });
  await page.route("**/api/**", async (route) => {
    const request = route.request();
    const path = new URL(request.url()).pathname.replace("/api/", "");
    const method = request.method();
    const answer = (data: unknown) => route.fulfill({ json: { data, meta: { page: 1, per_page: 20, total: 1 } } });
    if (path === "me") return route.fallback();
    if (path === "stages") return answer(stages);
    if (path === "deals/board") {
      const columns = stages.map((stage) => ({ stage, deals: stage.id === deal.stage_id ? [card()] : [] }));
      return answer(columns.map((column) => ({ ...column, total: column.deals.length })));
    }
    if (path === "deals") return route.fulfill({ json: { data: [card()], meta: { page: 1, per_page: 20, total: 1 }, counts: dealCounts([card()]) } });
    if (path === `deals/${id}` && method === "GET") return answer(deal);
    const contact = /^contacts\/([\w-]+)$/.exec(path)?.[1];
    if (contact && contact !== "searches") {
      if (method === "PATCH") {
        sent.push({ path: "contact", body: request.postDataJSON() });
        const contacts = deal.missing?.contacts.filter(({ contact_id }) => contact_id !== contact) ?? [];
        deal = { ...deal, missing: { deal: deal.missing?.deal ?? [], contacts } };
      }
      return answer({
        id: contact,
        version: 1,
        contact_type: "person",
        name: contact === bia.contact_id ? bia.name : caio.name,
        whatsapp: "+5562999990000",
        profiles: [],
        labels: [],
        first_contact_on: "2026-12-01",
        legal_basis: "pre_contract",
      });
    }
    const ending = /^deals\/[\w-]+\/(close|lose|reopen)$/.exec(path)?.[1];
    if (ending) {
      const body = request.postDataJSON();
      sent.push({ path: ending, body });
      const change = {
        close: { stage_id: closed, closed_on: body.closed_on, missing: null },
        lose: { stage_id: lost, loss_reason: body.reason, missing: null },
        reopen: { stage_id: body.stage_id, closed_on: null, missing: { deal: [], contacts: [] } },
      }[ending as "close" | "lose" | "reopen"];
      deal = { ...deal, ...change, version: deal.version + 1 };
      return answer({ id, version: deal.version, stage_id: deal.stage_id });
    }
    return answer([]);
  });
  return { sent };
}

async function open(page: Page, path: string, width: number, colorScheme: "light" | "dark" = "light") {
  await page.setViewportSize({ width, height: 800 });
  await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
  await page.goto(path);
}

// After a failure of ours, nobody knows whether it was saved.
const mayBeSaved = (name: string) => `O envio de “${name}” pode ter sido salvo. Confira antes de repetir.`;
const button = (page: Page, name: string | RegExp) => page.getByRole("button", { name, exact: true });
const mover = (page: Page) => button(page, `Mover negócio de ${bia.name}`);

async function sendTo(page: Page, stage: string) {
  await mover(page).click();
  await page.getByRole("dialog").getByRole("radio", { name: stage, exact: true }).click();
  await button(page, "Mover").click();
}

async function expectNothingCut(page: Page) {
  const dialog = page.getByRole("dialog");
  const cut = await dialog.evaluate((sheet) =>
    [sheet, ...sheet.querySelectorAll<HTMLElement>(":scope > div, section, button")]
      .filter((element) => !element.closest(".sr-only") && element.scrollWidth > element.clientWidth + 1)
      .map((element) => element.textContent),
  );
  expect(cut).toEqual([]);
}

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`closing warns about a request to erase at ${width}px ${colorScheme}`, async ({ page }) => {
      const { sent } = await serve(page, { erasure_request_ids: ["pedido"], fee: { amount_cents: 910_000, percentage: "2.6", typed: "percentage" }, missing: { deal: [], contacts: [] } });
      await open(page, `/negocios/${id}`, width, colorScheme);
      await button(page, "Fechar negócio").click();
      const sheet = page.getByRole("dialog");
      await expect(sheet.getByText("Há um pedido para apagar os dados de quem participa deste negócio.")).toBeVisible();
      await expectAccessible(page, width);
      await expectNothingCut(page);
      if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/fechar-${width}-${colorScheme}.png` });
      await sheet.getByRole("button", { name: "Fechar negócio" }).click();
      await expect(page.getByText("Negócio fechado.")).toBeVisible();
      expect(sent.at(-1)?.body.erasure_request_ids).toEqual(["pedido"]);
    });
  }
}

for (const width of [360, 768, 1024, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`the three sheets have no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await serve(page);
      await open(page, `/negocios/${id}`, width, colorScheme);
      await button(page, "Fechar negócio").click();
      await expect(page.getByLabel("CPF", { exact: true })).toBeVisible();
      await expectAccessible(page, width);
      await expectNothingCut(page);
      await page.getByRole("dialog").getByRole("button", { name: "Fechar negócio" }).click();
      await expect(page.getByText("Faltam 5 itens para fechar.")).toBeAttached();
      await button(page, `Salvar dados de ${bia.name}`).click();
      await expect(page.getByLabel("CPF", { exact: true })).toBeFocused();
      await expectAccessible(page, width);
      await expectNothingCut(page);
      await button(page, "Cancelar").click();
      await expect(button(page, "Fechar negócio")).toBeFocused();

      await button(page, "Mover para").click();
      await page.getByRole("radio", { name: "Perdido" }).click();
      await button(page, "Mover").click();
      await page.getByRole("radio", { name: "Outro" }).click();
      await button(page, "Marcar como perdido").click();
      await expect(page.getByLabel("Conte o que aconteceu")).toBeFocused();
      await expectAccessible(page, width);
      await expectNothingCut(page);
    });

    test(`reopening and the ended cards have no axe violations at ${width}px ${colorScheme}`, async ({ page }) => {
      await serve(page, { stage_id: closed, closed_on: "2026-12-20", missing: null });
      await open(page, "/negocios", width, colorScheme);
      await expect(page.getByText("Fechado em 20/12/2026")).toBeVisible();
      await expectAccessible(page, width);
      await sendTo(page, "Novo");
      await expect(page.getByLabel("Voltar para a etapa")).toHaveValue(novo);
      await button(page, "Reabrir negócio").click();
      await expect(page.getByLabel("Motivo")).toBeFocused();
      await expectAccessible(page, width);
      await expectNothingCut(page);
    });
  }
}

test("a deal is closed by keyboard from the board, filling in who buys", async ({ page }) => {
  const { sent } = await serve(page);
  await open(page, "/negocios", 1280);
  await button(page, `Arrastar negócio de ${bia.name}`).focus();
  await page.keyboard.press("Space");
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("Space");
  await expect(page.getByRole("heading", { name: `Fechar negócio de ${bia.name}` })).toBeFocused();
  await page.getByLabel("Honorários em %").fill("2,6");
  await page.keyboard.press("Tab");
  await expect(page.getByLabel("Honorários em reais")).toHaveValue("9.100,00");

  const first = page.getByRole("form", { name: `Dados de ${bia.name}` });
  await first.getByLabel("CPF").fill("529.982.247-25");
  await first.getByLabel("RG", { exact: true }).fill("1234567");
  await first.getByLabel("CEP").fill("74000000");
  await first.getByLabel("Rua").fill("Rua Inventada");
  await first.getByLabel("Número").fill("10");
  await first.getByLabel("Bairro").fill("Centro");
  await first.getByLabel("Cidade").fill("Goiânia");
  await first.getByLabel("Estado (UF)").fill("GO");
  await first.getByLabel("Cidade").press("Enter");
  await expect(page.getByText(`${bia.name}: dados completos`, { exact: true })).toBeVisible();
  await expect(page.getByRole("heading", { name: caio.name })).toBeFocused();
  await page.getByLabel("RG", { exact: true }).fill("7654321");
  await page.getByRole("dialog").getByRole("button", { name: "Fechar negócio" }).click();
  await expect(page.getByText(`Salve os dados de ${caio.name} para fechar o negócio.`)).toBeInViewport({ ratio: 1 });
  await expect(button(page, `Salvar dados de ${caio.name}`)).toBeFocused();
  await expectAccessible(page, 1280);
  await page.getByLabel("RG", { exact: true }).press("Enter");
  const confirm = page.getByRole("dialog").getByRole("button", { name: "Fechar negócio" });
  await expect(confirm).toBeFocused();
  await confirm.press("Enter");
  await expect(page.getByText("Negócio fechado.")).toBeVisible();
  await expect(page.getByRole("region", { name: "Fechado" }).getByText(/^Fechado em/)).toBeVisible();
  await expect(mover(page)).toBeFocused();
  expect(sent.map(({ path }) => path)).toEqual(["contact", "contact", "close"]);
  expect(sent.at(-1)?.body).toMatchObject({ version: 1, sale_value_cents: 35_000_000, fee: { percentage: "2.6" } });
});

test("cancelling leaves the card where it was, and Esc asks before discarding", async ({ page }) => {
  const { sent } = await serve(page);
  await open(page, "/negocios", 360);
  await sendTo(page, "Fechado");
  await expect(page.getByRole("heading", { name: `Fechar negócio de ${bia.name}` })).toBeFocused();
  await page.getByLabel("Honorários em reais").fill("9.100");
  await page.keyboard.press("Escape");
  await button(page, "Descartar").click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(mover(page)).toBeFocused();
  await expect(page.getByRole("region", { name: "Documentação" }).getByRole("link", { name: bia.name })).toBeVisible();
  expect(sent).toEqual([]);
});

test("a deal is lost and another reopened from the open card", async ({ page }) => {
  const { sent } = await serve(page, { stage_id: closed, closed_on: "2026-12-20", missing: null });
  await open(page, `/negocios/${id}`, 1280);
  await button(page, "Reabrir").click();
  await expect(page.getByLabel("Voltar para a etapa")).toHaveValue(documentation);
  await page.getByLabel("Motivo").fill("Banco pediu outro contrato");
  await button(page, "Reabrir negócio").click();
  await expect(page.getByText("Negócio reaberto.")).toBeVisible();
  await button(page, "Mover para").click();
  await page.getByRole("radio", { name: "Perdido" }).click();
  await button(page, "Mover").click();
  await page.getByRole("radio", { name: "Sem resposta" }).click();
  await button(page, "Marcar como perdido").click();
  await expect(page.getByText("Negócio marcado como perdido.")).toBeVisible();
  await expect(button(page, "Mover para")).toBeFocused();
  expect(sent).toEqual([
    { path: "reopen", body: { version: 1, stage_id: documentation, reason: "Banco pediu outro contrato" } },
    { path: "lose", body: { version: 2, reason: "no_answer" } },
  ]);
});

for (const width of [360, 1280]) {
  test(`a deal reopened by mistake closes again with the date that it had, at ${width}px`, async ({ page }) => {
    const { sent } = await serve(page, {
      stage_id: closed,
      closed_on: "2026-12-20",
      fee: { amount_cents: 910_000, percentage: "2.6", typed: "percentage" },
      missing: null,
    });
    await open(page, `/negocios/${id}`, width);
    await button(page, "Reabrir").click();
    const sheet = page.getByRole("dialog");
    await expect(sheet).toContainText("Ao fechar, confira a data: ela pode vir com o dia de hoje.");
    await expect(sheet.getByText("Se a comissão já entrou, ela continua no livro. Confira em Comissões antes de confirmar a nova.")).toBeVisible();
    await expectAccessible(page, width);
    await expectNothingCut(page);
    await sheet.getByLabel("Motivo").fill("Valor errado");
    await sheet.getByRole("button", { name: "Reabrir negócio" }).click();
    await expect(page.getByText("Negócio reaberto.")).toBeVisible();
    await expect(sheet).toHaveCount(0);

    await button(page, "Fechar negócio").click();
    await expect(sheet.getByLabel("Honorários em %")).toHaveValue("2,6");
    await expect(sheet.getByLabel("Data de fechamento")).toHaveValue("2026-12-20");
    await expect(sheet.getByText("Esta data veio do fechamento anterior. Troque se mudou.")).toBeVisible();
    await expectAccessible(page, width);
    await expectNothingCut(page);
    await sheet.getByRole("button", { name: "Fechar negócio" }).click();
    await expect(page.getByText(/^Negócio fechado em 20\/12\/2026/)).toBeVisible();
    expect(sent.map(({ path, body }) => [path, body.closed_on])).toEqual([["reopen", undefined], ["close", "2026-12-20"]]);
  });
}

test("a fee typed as soon as the deal is loaded is the one that is saved", async ({ page }) => {
  const { sent } = await serve(page, {
    fee: { amount_cents: 910_000, percentage: "2.6", typed: "percentage" },
    missing: { deal: [], contacts: [] },
  });
  await open(page, `/negocios/${id}`, 1280);
  await page.evaluate(() => {
    const observer = new MutationObserver(() => {
      const isReady = document.querySelector("[role=dialog] button[form]")?.textContent === "Fechar negócio";
      const field = [...document.querySelectorAll("label")].find((label) => label.textContent === "Honorários em %")?.control;
      if (!isReady || !(field instanceof HTMLInputElement)) return;
      observer.disconnect();
      field.focus();
      field.select();
      document.execCommand("insertText", false, "3");
    });
    observer.observe(document.body, { subtree: true, childList: true, characterData: true });
  });
  await button(page, "Fechar negócio").click();
  const confirm = page.getByRole("dialog").getByRole("button", { name: "Fechar negócio" });
  await expect(page.getByLabel("Honorários em %")).toHaveValue("3");
  await confirm.click();
  await expect(page.getByText("Negócio fechado.")).toBeVisible();
  expect(sent[0]?.body).toMatchObject({ fee: { percentage: "3" } });
});

for (const { width, height } of [
  { width: 360, height: 800 },
  { width: 1280, height: 720 },
  { width: 1280, height: 900 },
]) {
  test(`one click closes the deal right after typing the fee at ${width}x${height}`, async ({ page }) => {
    const { sent } = await serve(page, { missing: { deal: ["fee"], contacts: [] } });
    await open(page, `/negocios/${id}`, width);
    await page.setViewportSize({ width, height });
    await button(page, "Fechar negócio").click();
    const confirm = page.getByRole("dialog").getByRole("button", { name: "Fechar negócio" });
    await expect(confirm).toBeEnabled();
    await page.getByLabel("Honorários em reais").pressSequentially("9100");
    await clickLeavingTheField(page, confirm);
    await expect(page.getByText("Negócio fechado.")).toBeVisible();
    expect(sent.map(({ path }) => path)).toEqual(["close"]);
  });

  test(`one click closes the deal right after changing the value at ${width}x${height}`, async ({ page }) => {
    const { sent } = await serve(page, { missing: { deal: ["fee"], contacts: [] } });
    await open(page, `/negocios/${id}`, width);
    await page.setViewportSize({ width, height });
    await button(page, "Fechar negócio").click();
    const confirm = page.getByRole("dialog").getByRole("button", { name: "Fechar negócio" });
    await page.getByLabel("Honorários em %").fill("2");
    await page.getByLabel("Valor de venda em reais").fill("400000");
    await clickLeavingTheField(page, confirm);
    await expect(page.getByText("Negócio fechado.")).toBeVisible();
    expect(sent[0]?.body).toMatchObject({ sale_value_cents: 40_000_000, fee: { percentage: "2" } });
  });
}

test.describe("the page left behind", () => {
  // The open sheet covers the links of the page.
  async function goTo(page: Page, path: string) {
    await page.evaluate((to) => {
      (window as unknown as { next: { router: { push: (url: string) => void } } }).next.router.push(to);
    }, path);
    await expect(page).toHaveURL((url) => url.pathname === path);
  }
  async function leaveAndReturn(page: Page, path: string) {
    await goTo(page, "/configuracoes/perfil");
    await expect(page.getByRole("dialog").filter({ visible: true })).toHaveCount(0);
    await page.getByRole("heading", { level: 1 }).filter({ visible: true }).click();
    await page.waitForTimeout(300);
    await page.goBack();
    await expect(page).toHaveURL((url) => url.pathname === path);
  }
  const sheet = (page: Page) => page.getByRole("dialog").filter({ visible: true });
  // A page hidden with the cursor in the field may never tell it that the person left, and in Safari more often: it stays as
  // typed, "9100", which is read as the same amount. It is written as an amount when the person leaves the field.
  async function expectFeeKept(page: Page) {
    const fee = sheet(page).getByLabel("Honorários em reais");
    await fee.focus();
    await fee.blur();
    await expect(fee).toHaveValue("9.100,00");
  }

  for (const path of [`/negocios/${id}`, "/negocios"]) {
    const askFor = async (page: Page, stage: "Fechado" | "Perdido") => {
      if (path === "/negocios") return sendTo(page, stage);
      if (stage === "Fechado") return button(page, "Fechar negócio").click();
      await button(page, "Mover para").click();
      await sheet(page).getByRole("radio", { name: stage, exact: true }).click();
      return button(page, "Mover").click();
    };
    const where = path === "/negocios" ? "board" : "deal";

    test(`${where}: losing keeps what was typed, and ends once`, async ({ page }) => {
      const { sent } = await serve(page);
      await open(page, path, 1280);
      await askFor(page, "Perdido");
      await sheet(page).getByRole("radio", { name: "Outro" }).click();
      const text = sheet(page).getByLabel("Conte o que aconteceu");
      await text.fill("Desistiu da mudança");
      for (let visit = 0; visit < 2; visit++) {
        await leaveAndReturn(page, path);
        await expect(text).toHaveValue("Desistiu da mudança");
        await expect(sheet(page).getByRole("heading", { level: 2 })).toBeFocused();
      }
      await button(page, "Marcar como perdido").click();
      await expect(page.getByText("Negócio marcado como perdido.")).toBeVisible();
      expect(sent).toEqual([{ path: "lose", body: { version: 1, reason: "other", text: "Desistiu da mudança" } }]);
      await expect(sheet(page)).toHaveCount(0);
    });

    test(`${where}: closing keeps what was typed`, async ({ page }) => {
      const { sent } = await serve(page, { missing: { deal: ["fee"], contacts: [] } });
      await open(page, path, 1280);
      await askFor(page, "Fechado");
      const title = sheet(page).getByLabel("Título do imóvel");
      await expect(sheet(page).getByRole("button", { name: "Fechar negócio" })).toBeEnabled();
      await sheet(page).getByLabel("Honorários em reais").fill("9100");
      await title.fill("Casa Exemplo");
      await leaveAndReturn(page, path);
      await expect(title).toHaveValue("Casa Exemplo");
      await expect(sheet(page).getByRole("heading", { level: 2 })).toBeFocused();
      await expect(sheet(page).getByLabel("Honorários em reais")).toHaveValue("9.100,00");
      await sheet(page).getByRole("button", { name: "Fechar negócio" }).click();
      await expect(page.getByText("Negócio fechado.")).toBeVisible();
      expect(sent[0]?.body).toMatchObject({ property_title: "Casa Exemplo", fee: { amount_cents: 910_000 } });
    });

    test(`${where}: what is missing, told while away, has the focus on the way back`, async ({ page }) => {
      await serve(page, { missing: { deal: [], contacts: [] }, fee: { amount_cents: 910_000, percentage: "2.6", typed: "percentage" } });
      const answer = Promise.withResolvers<void>();
      const missing = { deal: ["property_title"], contacts: [] };
      let sent = 0;
      await page.route("**/api/deals/*/close", async (route) => {
        sent += 1;
        await answer.promise;
        await route.fulfill({ status: 422, json: { error: { code: "missing_to_close", field: null, message: "x", missing } } });
      });
      await open(page, path, 1280);
      await askFor(page, "Fechado");
      await sheet(page).getByRole("button", { name: "Fechar negócio" }).click();
      await expect.poll(() => sent).toBe(1);
      await goTo(page, "/configuracoes/perfil");
      answer.resolve();
      await expect(page.getByText("O negócio não foi fechado: faltam dados.")).toHaveCount(1);
      await page.goBack();
      const alert = sheet(page).locator("[data-slot=save-failure]");
      await expect(alert).toHaveText("Falta 1 item para fechar.");
      await expect(alert).toBeFocused();
    });

    test(`${where}: ended while away, the sheet is closed on the way back and another opens`, async ({ page }) => {
      await serve(page);
      const answer = Promise.withResolvers<void>();
      await open(page, path, 1280);
      await askFor(page, "Perdido");
      await sheet(page).getByRole("radio", { name: "Preço" }).click();
      await page.route("**/api/deals/*/lose", async (route) => {
        await answer.promise;
        await route.fallback();
      });
      await button(page, "Marcar como perdido").click();
      const leaving = leaveAndReturn(page, path);
      await expect(page).toHaveURL(/\/configuracoes\/perfil$/);
      answer.resolve();
      await leaving;
      await expect(page.getByText("Negócio marcado como perdido.")).toBeVisible();
      await expect(sheet(page)).toHaveCount(0);
      await (path === "/negocios" ? mover(page) : button(page, "Mover para")).click();
      await expect(sheet(page)).toBeVisible();
    });
  }

  for (const [path, width] of [["/negocios", 1280], [`/negocios/${id}`, 320]] as const) {
    test(`moving keeps the choice, with the focus on it, at ${path === "/negocios" ? "the board" : "the deal"}`, async ({ page }) => {
      await serve(page);
      await open(page, path, width);
      const opener = path === "/negocios" ? mover(page) : button(page, "Mover para");
      await opener.click();
      const choice = sheet(page).getByRole("radio", { name: "Novo", exact: true });
      await choice.click();
      await leaveAndReturn(page, path);
      await expect(choice).toBeChecked();
      await expect(choice).toBeFocused();
      await page.keyboard.press("Escape");
      await expect(sheet(page)).toHaveCount(0);
      await expect(opener).toBeFocused();
    });
  }

  test("reopening keeps the reason", async ({ page }) => {
    const { sent } = await serve(page, { stage_id: closed, closed_on: "2026-12-20", missing: null });
    await open(page, `/negocios/${id}`, 1280);
    await button(page, "Reabrir").click();
    await sheet(page).getByLabel("Motivo").fill("Banco pediu outro contrato");
    await leaveAndReturn(page, `/negocios/${id}`);
    await expect(sheet(page).getByLabel("Motivo")).toHaveValue("Banco pediu outro contrato");
    await expect(sheet(page).getByRole("heading", { level: 2 })).toBeFocused();
    await button(page, "Reabrir negócio").click();
    await expect(page.getByText("Negócio reaberto.")).toBeVisible();
    expect(sent[0]?.body).toMatchObject({ reason: "Banco pediu outro contrato" });
  });

  for (const [what, askFor, address, words] of [
    ["losing", "Perdido", "lose", "Não deu para confirmar se o negócio foi marcado como perdido"],
    ["moving", "Novo", "place", "Não deu para confirmar se o negócio foi movido"],
  ] as const) {
    test(`${what}: the focus goes to the failure that arrived while away`, async ({ page }) => {
      await serve(page);
      const answer = Promise.withResolvers<void>();
      await page.route(`**/api/deals/*/${address}`, async (route) => {
        await answer.promise;
        await route.fulfill({ status: 500, json: { error: { code: "internal", message: "x", field: null } } });
      });
      await open(page, "/negocios", 1280);
      await sendTo(page, askFor);
      if (askFor === "Perdido") {
        await sheet(page).getByRole("radio", { name: "Preço" }).click();
        await button(page, "Marcar como perdido").click();
      }
      const leaving = leaveAndReturn(page, "/negocios");
      await expect(page).toHaveURL(/\/configuracoes\/perfil$/);
      answer.resolve();
      await leaving;
      const failure = sheet(page).getByRole("alert");
      await expect(failure).toContainText(words);
      await expect.poll(() => failure.evaluate((alert) => alert.parentElement === document.activeElement)).toBe(true);
    });
  }

  for (const minutes of [0, 4, 6]) {
    test(`closing keeps the data typed for who buys, ${minutes} minutes away`, async ({ page }) => {
      await page.clock.install();
      await serve(page);
      await open(page, `/negocios/${id}`, 1280);
      await button(page, "Fechar negócio").click();
      const buyer = page.getByRole("form", { name: `Dados de ${bia.name}` });
      const typed = { CPF: "529.982.247-25", RG: "1234567", CEP: "74000-000", Rua: "Rua Inventada", Cidade: "Goiânia" };
      for (const [label, value] of Object.entries(typed)) await buyer.getByLabel(label, { exact: true }).fill(value);
      await sheet(page).getByLabel("Honorários em reais").fill("9100");
      await goTo(page, "/configuracoes/perfil");
      await page.clock.runFor(minutes * 60_000 + 500);
      await page.goBack();
      await expect(page).toHaveURL((url) => url.pathname === `/negocios/${id}`);
      await page.clock.runFor(1_000);
      for (const [label, value] of Object.entries(typed)) await expect(buyer.getByLabel(label, { exact: true })).toHaveValue(value);
      await expectFeeKept(page);
    });
  }

  for (const [stage, field] of [["Perdido", "Outro"], ["mover", "Novo"]] as const) {
    test(`board: ${stage === "mover" ? "moving" : "losing"} keeps the choice, 6 minutes away`, async ({ page }) => {
      await page.clock.install();
      await serve(page);
      await open(page, "/negocios", 1280);
      if (stage === "mover") await mover(page).click();
      else await sendTo(page, stage);
      const choice = sheet(page).getByRole("radio", { name: field, exact: true });
      await choice.click();
      await goTo(page, "/configuracoes/perfil");
      await page.clock.runFor(6 * 60_000);
      await page.goBack();
      await expect(page).toHaveURL((url) => url.pathname === "/negocios");
      await page.clock.runFor(1_000);
      await expect(choice).toBeChecked();
    });
  }

  const changed = (page: Page, { losesText = false } = {}) =>
    page.locator("[data-sonner-toast]").filter({
      hasText: `Um participante deste negócio mudou. ${losesText ? "O que você digitou não foi salvo. " : ""}Confira antes de continuar.`,
    });
  const expectFocusKept = (page: Page) => expect(page.locator(":focus")).toHaveCount(1);

  for (const [what, parties] of [
    ["left the deal", openDeal.parties.slice(0, 1)],
    ["was anonymized", openDeal.parties.map((party) => (party.is_main ? party : { ...party, name: "Pessoa removida", whatsapp: null }))],
    ["left with the broker", openDeal.parties.map((party) => (party.is_main ? party : { ...party, left_on: "2026-12-23" }))],
  ] as const) {
    for (const path of [`/negocios/${id}`, "/negocios"]) {
      test(`${path === "/negocios" ? "board" : "deal"}: closing goes away when a participant ${what} meanwhile`, async ({ page }) => {
        await serve(page);
        let isChanged = false;
        await page.route(`**/api/deals/${id}`, (route) =>
          isChanged ? route.fulfill({ json: { data: { ...openDeal, parties } } }) : route.fallback(),
        );
        await open(page, path, 1280);
        if (path === "/negocios") await sendTo(page, "Fechado");
        else await button(page, "Fechar negócio").click();
        await sheet(page).getByLabel("Honorários em reais").fill("9100");
        await goTo(page, "/configuracoes/perfil");
        isChanged = true;
        await page.goBack();
        await expect(changed(page, { losesText: true })).toHaveCount(1);
        await expect(sheet(page)).toHaveCount(0);
        await expect(path === "/negocios" ? mover(page) : button(page, "Fechar negócio")).toBeFocused();
        expect(await page.locator("input").evaluateAll((all) => all.some((one) => /^(9100|9\.100,00)$/.test((one as HTMLInputElement).value)))).toBe(false);
        await expect(changed(page, { losesText: true })).not.toContainText(caio.name);
      });
    }
  }

  for (const [opener, field] of [
    ["Editar Imóvel e valores", "Título do imóvel (opcional)"],
    ["Adicionar participante", undefined],
    ["Novo follow-up", "O que fazer?"],
    ["Registrar contato", "Detalhes (opcional)"],
  ] as const) {
    test(`deal: "${opener}" goes away when a participant left meanwhile, and the comment stays`, async ({ page }) => {
      await serve(page);
      let isChanged = false;
      const parties = openDeal.parties.slice(0, 1);
      await page.route(`**/api/deals/${id}`, (route) =>
        isChanged ? route.fulfill({ json: { data: { ...openDeal, parties } } }) : route.fallback(),
      );
      await open(page, `/negocios/${id}`, 1280);
      await button(page, "Comentar").click();
      const comment = page.getByRole("textbox", { name: "Escreva um comentário" });
      await comment.fill("Comentário digitado");
      await button(page, opener).click();
      if (field) await sheet(page).getByLabel(field, { exact: true }).fill("Texto digitado");
      await goTo(page, "/configuracoes/perfil");
      isChanged = true;
      await page.goBack();
      await expect(changed(page, { losesText: field !== undefined })).toHaveCount(1);
      await expect(sheet(page)).toHaveCount(0);
      await expect(button(page, opener)).toBeFocused();
      await expect(comment).toHaveValue("Comentário digitado");
    });
  }

  const others = { "is another": { ...caio }, "was anonymized": { ...bia, name: "Pessoa removida" } };
  for (const [what, stage, field] of [
    ["losing", "Perdido", "Conte o que aconteceu"],
    ["reopening", "Documentação", "Motivo"],
    ["moving", undefined, undefined],
  ] as const) {
    for (const change of ["is another", "was anonymized"] as const) {
      for (const isTyped of field ? [true, false] : [false]) {
        test(`board: ${what} goes away when the customer ${change} meanwhile${isTyped ? ", saying that the text is lost" : ""}`, async ({ page }) => {
          await serve(page, what === "reopening" ? { stage_id: closed, closed_on: "2026-12-20", missing: null } : {});
          let isChanged = false;
          await page.route("**/api/deals/board*", async (route) => {
            if (!isChanged) return route.fallback();
            const deal = { ...openDeal, customer: others[change], checklist: { done: 0, total: 0 } };
            const data = stages.map((one, index) => ({ stage: one, total: index ? 0 : 1, deals: index ? [] : [deal] }));
            return route.fulfill({ json: { data } });
          });
          await open(page, "/negocios", 1280);
          if (stage) await sendTo(page, stage);
          else await mover(page).click();
          if (isTyped && field) {
            if (what === "losing") await sheet(page).getByRole("radio", { name: "Outro" }).click();
            await sheet(page).getByLabel(field).fill("Texto digitado");
          }
          await goTo(page, "/configuracoes/perfil");
          isChanged = true;
          await page.goBack();
          await expect(changed(page, { losesText: isTyped })).toHaveCount(1);
          await expect(sheet(page)).toHaveCount(0);
          await expect(page.getByText(bia.name)).toHaveCount(0);
          await expectFocusKept(page);
        });
      }
    }
  }

  for (const [what, status] of [["the same", 200], ["of another customer", 200], ["refused", 403], ["unread", 500]] as const) {
    test(`board: the card is out of the first reading, and the deal is ${what}`, async ({ page }) => {
      await serve(page);
      let isAway = false;
      const parties = what === "of another customer" ? [{ ...openDeal.parties[1]!, is_main: true }] : openDeal.parties;
      await page.route("**/api/deals/board*", (route) =>
        isAway ? route.fulfill({ json: { data: stages.map((stage) => ({ stage, total: 0, deals: [] })) } }) : route.fallback(),
      );
      await page.route(`**/api/deals/${id}`, (route) => {
        if (status === 200) return route.fulfill({ json: { data: { ...openDeal, parties } } });
        const code = status === 403 ? "forbidden" : "internal";
        return route.fulfill({ status, json: { error: { code, message: "x", field: null } } });
      });
      await open(page, "/negocios", 1280);
      await sendTo(page, "Perdido");
      await sheet(page).getByRole("radio", { name: "Outro" }).click();
      const text = sheet(page).getByLabel("Conte o que aconteceu");
      await text.fill("Texto digitado");
      await goTo(page, "/configuracoes/perfil");
      isAway = true;
      const read = page.waitForResponse((response) => response.url().endsWith(`/api/deals/${id}`));
      await page.goBack();
      await read;
      await page.waitForTimeout(300);
      const refused = page.getByText("Este negócio não está mais disponível. O que você digitou não foi salvo.");
      await expect(changed(page, { losesText: true })).toHaveCount(what === "of another customer" ? 1 : 0);
      await expect(refused).toHaveCount(what === "refused" ? 1 : 0);
      if (what === "the same" || what === "unread") await expect(text).toHaveValue("Texto digitado");
      else await expect(sheet(page)).toHaveCount(0);
    });
  }

  for (const isTyped of [true, false]) {
    test(`deal: the description being edited goes away when its only customer is anonymized, ${isTyped ? "with" : "without"} text`, async ({ page }) => {
      await serve(page);
      let isChanged = false;
      const start = { ...openDeal, parties: openDeal.parties.slice(0, 1), description: "Descrição antiga" };
      const parties = start.parties.map((party) => ({ ...party, name: "Pessoa removida", whatsapp: null }));
      await page.route(`**/api/deals/${id}`, (route) =>
        route.fulfill({ json: { data: isChanged ? { ...start, parties, description: null } : start } }),
      );
      await open(page, `/negocios/${id}`, 1280);
      await button(page, "Editar Descrição").click();
      const description = page.getByRole("textbox", { name: "Descrição" });
      await expect(description).toHaveValue("Descrição antiga");
      if (isTyped) await description.fill("Descrição antiga e mais");
      await goTo(page, "/configuracoes/perfil");
      isChanged = true;
      await page.goBack();
      await expect(changed(page, { losesText: isTyped })).toHaveCount(1);
      await expect(description).toHaveCount(0);
      await expect(page.getByText("Sem descrição.")).toBeVisible();
      await expectFocusKept(page);
    });
  }

  test("list: the deal could not be read, and the next reading of the list brings another customer", async ({ page }) => {
    await serve(page);
    let readings = 0;
    await page.route("**/api/deals?*", (route) => {
      if (!readings) return route.fallback();
      const data = readings++ > 1 ? [{ ...openDeal, customer: caio, checklist: { done: 0, total: 0 } }] : [];
      return route.fulfill({ json: { data, meta: { page: 1, per_page: 20, total: data.length }, counts: dealCounts(data) } });
    });
    await page.route(`**/api/deals/${id}`, (route) =>
      route.fulfill({ status: 500, json: { error: { code: "internal", message: "x", field: null } } }),
    );
    await open(page, "/negocios?ver=lista", 1280);
    await sendTo(page, "Perdido");
    await sheet(page).getByRole("radio", { name: "Outro" }).click();
    await sheet(page).getByLabel("Conte o que aconteceu").fill("Texto digitado");
    await goTo(page, "/configuracoes/perfil");
    readings = 1;
    const read = page.waitForResponse((response) => response.url().endsWith(`/api/deals/${id}`));
    await page.goBack();
    await read;
    await page.waitForTimeout(300);
    await expect(sheet(page)).toHaveCount(1);
    await page.evaluate(() => window.dispatchEvent(new Event("visibilitychange")));
    await expect(changed(page, { losesText: true })).toHaveCount(1);
    await expect(sheet(page)).toHaveCount(0);
  });

  for (const how of ["saved", "changed for another person"]) {
    test(`closing: data of who buys that was ${how} is not said to be lost when the deal is refused`, async ({ page }) => {
      await serve(page, { missing: { deal: ["fee"], contacts: [{ ...bia, fields: ["document"] }] } });
      const davi = { ...caio, contact_id: uuid("b3"), name: "Davi Teste" };
      let isRefused = false;
      let isReplaced = false;
      const parties = [{ ...davi, role: "buyer", whatsapp: null, is_main: true }];
      await page.route(`**/api/deals/${id}`, (route) => {
        if (isRefused) return route.fulfill({ status: 403, json: { error: { code: "forbidden", message: "x", field: null } } });
        if (route.request().method() === "PATCH") isReplaced = true;
        if (!isReplaced) return route.fallback();
        return route.fulfill({ json: { data: { ...openDeal, version: 2, parties, missing: { deal: ["fee"], contacts: [] } } } });
      });
      if (how !== "saved") {
        await page.route(`**/api/contacts/${bia.contact_id}`, (route) =>
          route.request().method() === "PATCH"
            ? route.fulfill({ status: 422, json: { error: { code: "invalid", message: "Já existe.", field: "document" } } })
            : route.fallback(),
        );
        await page.route("**/api/contacts/searches", (route) =>
          route.fulfill({ json: { data: [{ id: davi.contact_id, name: davi.name }], meta: { page: 1, per_page: 1, total: 1 } } }),
        );
      }
      await open(page, "/negocios", 1280);
      await sendTo(page, "Fechado");
      const buyer = sheet(page).getByRole("form", { name: `Dados de ${bia.name}` });
      await buyer.getByLabel("CPF").fill("529.982.247-25");
      await buyer.getByRole("button", { name: /^Salvar/ }).click();
      if (how !== "saved") await sheet(page).getByRole("button", { name: `Usar ${davi.name} neste negócio` }).click();
      await expect(buyer).toHaveCount(0);
      await goTo(page, "/configuracoes/perfil");
      isRefused = true;
      await page.goBack();
      await expect(page.getByText("Este negócio não está mais disponível.")).toHaveCount(1);
      await expect(sheet(page)).toHaveCount(0);
      await expect(page.getByText("O que você digitou não foi salvo.")).toHaveCount(0);
    });
  }

  test("deal: the sheet stays when nobody left", async ({ page }) => {
    await serve(page);
    let isChanged = false;
    const parties = [...openDeal.parties, { ...caio, contact_id: uuid("b3"), name: "Davi Teste", role: "guarantor", is_main: false }];
    await page.route(`**/api/deals/${id}`, (route) =>
      isChanged ? route.fulfill({ json: { data: { ...openDeal, version: 2, parties } } }) : route.fallback(),
    );
    await open(page, `/negocios/${id}`, 1280);
    await button(page, "Fechar negócio").click();
    await sheet(page).getByLabel("Honorários em reais").fill("9100");
    await goTo(page, "/configuracoes/perfil");
    isChanged = true;
    const read = page.waitForResponse((response) => response.url().endsWith(`/api/deals/${id}`));
    await page.goBack();
    await read;
    await page.waitForTimeout(500);
    await expectFeeKept(page);
    await expect(changed(page)).toHaveCount(0);
  });

  for (const [what, path, status, code] of [
    ["the deal", `deals/${id}`, 403, "forbidden"],
    ["who buys", `contacts/${bia.contact_id}`, 404, "not_found"],
  ] as const) {
    test(`closing from the board: ${what}, refused on the way back, is not shown from the earlier reading`, async ({ page }) => {
      await serve(page);
      let isRefused = false;
      await page.route(`**/api/${path}`, (route) =>
        isRefused ? route.fulfill({ status, json: { error: { code, message: "x", field: null } } }) : route.fallback(),
      );
      await open(page, "/negocios", 1280);
      await sendTo(page, "Fechado");
      const buyer = sheet(page).getByRole("form", { name: `Dados de ${bia.name}` });
      await buyer.getByLabel("Rua", { exact: true }).fill("Rua Inventada");
      await goTo(page, "/configuracoes/perfil");
      isRefused = true;
      await page.goBack();
      if (what === "the deal") {
        await expect(sheet(page)).toHaveCount(0);
        await expect(page.getByText("Este negócio não está mais disponível. O que você digitou não foi salvo.")).toHaveCount(1);
        return;
      }
      await expect(sheet(page).getByText("Este cliente não está mais disponível.")).toBeVisible();
      await expect(page.getByText("O que você digitou não foi salvo.")).toHaveCount(1);
      await expect(buyer).toHaveCount(0);
      await expect(sheet(page).getByRole("button", { name: "Tentar novamente" })).toHaveCount(0);
    });
  }

  test("two deals left behind keep each its own sheet, with the focus in it", async ({ page }) => {
    await serve(page);
    const other = uuid("d2");
    const parties = [{ ...caio, role: "buyer" as const, whatsapp: "+5562999990001", is_main: true }];
    await page.route(`**/api/deals/${other}`, (route) => route.fulfill({ json: { data: { ...openDeal, id: other, parties } } }));
    const typed = [
      { deal: id, name: bia.name, text: "Desistiu da mudança" },
      { deal: other, name: caio.name, text: "Comprou outro" },
    ];
    await open(page, "/negocios", 1280);
    for (const { deal, text } of typed) {
      await goTo(page, `/negocios/${deal}`);
      await button(page, "Mover para").click();
      await sheet(page).getByRole("radio", { name: "Perdido", exact: true }).click();
      await button(page, "Mover").click();
      await sheet(page).getByRole("radio", { name: "Outro" }).click();
      await sheet(page).getByLabel("Conte o que aconteceu").fill(text);
    }
    for (const { deal, name, text } of [typed[0]!, typed[1]!, typed[0]!]) {
      await (deal === id ? page.goBack() : page.goForward());
      await expect(page).toHaveURL((url) => url.pathname === `/negocios/${deal}`);
      await expect(sheet(page)).toHaveCount(1);
      await expect(sheet(page).getByLabel("Conte o que aconteceu")).toHaveValue(text);
      await expect(sheet(page).getByRole("heading", { name: `Marcar negócio de ${name} como perdido` })).toBeFocused();
    }
  });

  test.describe("what is read again before sending", () => {
    const person = (contact_id: string, name: string) => ({ contact_id, name, role: "buyer" as const, whatsapp: "+5562999990000", is_main: contact_id === bia.contact_id });
    const hold = { until: "2099-01-10", broker_name: "Davi Teste", customer_leaves: true, deal_leaves: false, leaves_outside_deal: false, property_leaves: false, leaving_contact_ids: [bia.contact_id] };
    const both = [person(bia.contact_id, bia.name), person(caio.contact_id, caio.name)];
    const ready = { missing: { deal: [], contacts: [] }, parties: both, hold };
    type Reading = Partial<Schemas["DealDto"]> | number | Promise<Partial<Schemas["DealDto"]> | void>;

    // After `leave`, each reading of the deal is the next of `readings`; the last one repeats.
    async function openSheet(page: Page, ending: "close" | "lose", readings: Reading[], start: Partial<Schemas["DealDto"]> = ready) {
      const { sent } = await serve(page, start);
      let current: Partial<Schemas["DealDto"]> = start;
      const state = { isAway: false, reads: 0 };
      await page.route(`**/api/deals/${id}`, async (route) => {
        state.reads += 1;
        if (state.isAway) {
          const next = readings.length > 1 ? readings.shift() : readings[0];
          if (typeof next === "number") return route.fulfill({ status: next, json: { error: { code: "internal", message: "x", field: null } } });
          current = { ...current, ...(await next) };
        }
        return route.fulfill({ json: { data: { ...openDeal, ...current } } });
      });
      await open(page, `/negocios/${id}`, page.viewportSize()?.width ?? 1280);
      if (ending === "close") {
        await button(page, "Fechar negócio").click();
        await sheet(page).getByLabel("Honorários em reais").fill("9100");
      } else {
        await button(page, "Mover para").click();
        await sheet(page).getByRole("radio", { name: "Perdido", exact: true }).click();
        await button(page, "Mover").click();
        await sheet(page).getByRole("radio", { name: "Preço" }).click();
      }
      const send = sheet(page).getByRole("button", { name: ending === "close" ? "Fechar negócio" : "Marcar como perdido" });
      await expect(send).toBeVisible();
      return { sent, send, state };
    }
    async function leaveAndComeBack(page: Page, state: { isAway: boolean; reads: number }) {
      await goTo(page, "/configuracoes/perfil");
      Object.assign(state, { isAway: true, reads: 0 });
      await page.goBack();
      await expect(sheet(page)).toBeVisible();
    }
    const changedNotice = (page: Page) => sheet(page).getByText("Este negócio mudou enquanto você estava em outra página.");

    for (const ending of ["close", "lose"] as const) {
      test(`${ending}: waits for the new reading, and sends once`, async ({ page }) => {
        const answer = Promise.withResolvers<void>();
        const { sent, send, state } = await openSheet(page, ending, [answer.promise]);
        await leaveAndComeBack(page, state);
        const waiting = sheet(page).getByRole("button", { name: "Verificando…" });
        await expect(waiting).toHaveAttribute("aria-disabled", "true");
        await expect(sheet(page).getByText("Davi Teste").first()).toBeVisible();
        // A forced click does not wait for the sheet to slide in.
        await expect(waiting).toBeInViewport({ ratio: 1 });
        await waiting.click({ force: true });
        answer.resolve();
        await expect(send).toBeVisible();
        await expect(changedNotice(page)).toHaveCount(0);
        expect(sent).toHaveLength(0);
        await send.click();
        await expect.poll(() => sent.length).toBe(1);
        expect(sent[0]?.body).toMatchObject({ version: 1, confirms_customer_leaves: true });
      });

      test(`${ending}: another version is said, with the focus, and only a new click sends`, async ({ page }) => {
        await page.setViewportSize({ width: 320, height: 800 });
        const { sent, send, state } = await openSheet(page, ending, [{ version: 7, property_title: "Casa de outro título" }]);
        await leaveAndComeBack(page, state);
        await expect(changedNotice(page)).toBeInViewport();
        await expect(page.locator(":focus")).toContainText("Este negócio mudou");
        await expect(sheet(page).getByText("O que você digitou continua aqui; os outros campos mostram os valores novos.")).toHaveCount(ending === "close" ? 1 : 0);
        if (ending === "close") {
          await expect(sheet(page).getByLabel("Título do imóvel")).toHaveValue("Casa de outro título");
          await expectFeeKept(page);
        } else await expect(sheet(page).getByRole("radio", { name: "Preço" })).toBeChecked();
        expect(sent).toHaveLength(0);
        await leaveAndComeBack(page, state);
        await expect(send).toBeVisible();
        await expect(changedNotice(page)).toHaveCount(0);
        await send.click();
        await expect.poll(() => sent.length).toBe(1);
        expect(sent[0]?.body).toMatchObject({ version: 7 });
      });

      test(`${ending}: who leaves changed, and the warning takes the focus`, async ({ page }) => {
        const leaving_contact_ids = [bia.contact_id, caio.contact_id];
        const { sent, state } = await openSheet(page, ending, [{ hold: { ...hold, leaving_contact_ids } }]);
        await leaveAndComeBack(page, state);
        await expect(page.locator(":focus")).toContainText("O que sai da imobiliária mudou.");
        await expect(page.locator(":focus")).toContainText(caio.name);
        expect(sent).toHaveLength(0);
      });

      test(`${ending}: the reading fails, nothing is sent and the sheet says why`, async ({ page }) => {
        const { sent, send, state } = await openSheet(page, ending, [500, 500, 500, 500, {}]);
        await leaveAndComeBack(page, state);
        const failed = sheet(page).getByText("Não foi possível atualizar os dados. Tente de novo para continuar.");
        await expect(failed).toBeVisible({ timeout: 15_000 });
        await expect(sheet(page).getByRole("button", { name: "Tentar novamente" })).toHaveCount(1);
        await send.click();
        await expect(failed).toHaveCount(0, { timeout: 15_000 });
        expect(sent).toHaveLength(0);
        await send.click();
        await expect.poll(() => sent.length).toBe(1);
      });

      test(`${ending}: without network, the sheet says so and sends only after a new click`, async ({ page, context }) => {
        const { sent, send, state } = await openSheet(page, ending, [{}]);
        await goTo(page, "/configuracoes/perfil");
        state.isAway = true;
        await expect(sheet(page)).toHaveCount(0);
        await context.setOffline(true);
        await expect.poll(() => page.evaluate(() => navigator.onLine)).toBe(false);
        await page.goBack();
        const offline = sheet(page).getByText("Sem conexão. Dá para enviar quando a internet voltar.");
        await expect(offline).toBeVisible();
        await send.click();
        await context.setOffline(false);
        await expect(offline).toHaveCount(0);
        expect(sent).toHaveLength(0);
        await send.click();
        await expect.poll(() => sent.length).toBe(1);
      });

      test(`${ending}: somebody else ended the deal, and the sheet closes saying it`, async ({ page }) => {
        const { sent, state } = await openSheet(page, ending, [{ version: 2, closed_on: "2026-12-24", stage_id: closed }]);
        await goTo(page, "/configuracoes/perfil");
        state.isAway = true;
        await page.goBack();
        await expect(page.getByText("Este negócio mudou em outro lugar. A página já mostra a versão atual. O que você digitou não foi salvo.")).toHaveCount(1);
        await expect(sheet(page)).toHaveCount(0);
        expect(sent).toHaveLength(0);
      });
    }

    test("close: what is typed as soon as another version arrives stays, and the notice has the focus before it", async ({ page }) => {
      const answer = Promise.withResolvers<Partial<Schemas["DealDto"]>>();
      const { sent, send, state } = await openSheet(page, "close", [answer.promise]);
      await goTo(page, "/configuracoes/perfil");
      Object.assign(state, { isAway: true, reads: 0 });
      await page.goBack();
      await expect(sheet(page).getByRole("button", { name: "Verificando…" })).toBeVisible();
      await page.evaluate(() => {
        const observer = new MutationObserver(() => {
          const dialog = [...document.querySelectorAll("[role=dialog]")].find((one) => one.checkVisibility());
          const isReady = dialog?.querySelector("button[form]")?.textContent === "Fechar negócio";
          const field = [...(dialog?.querySelectorAll("label") ?? [])].find((label) => label.textContent === "Título do imóvel")?.control;
          if (!isReady || !(field instanceof HTMLInputElement)) return;
          observer.disconnect();
          document.documentElement.dataset.focusBefore = document.activeElement?.textContent ?? "";
          field.focus();
          field.select();
          document.execCommand("insertText", false, "Casa digitada na volta");
        });
        observer.observe(document.body, { subtree: true, childList: true, characterData: true });
      });
      answer.resolve({ version: 7, property_title: "Casa de outro título" });
      await expect(changedNotice(page)).toHaveCount(1);
      await page.waitForTimeout(300);
      await expect(sheet(page).getByLabel("Título do imóvel")).toHaveValue("Casa digitada na volta");
      expect(await page.evaluate(() => document.documentElement.dataset.focusBefore)).toContain("Este negócio mudou");
      await send.click();
      await expect.poll(() => sent.length).toBe(1);
      expect(sent[0]?.body).toMatchObject({ version: 7, property_title: "Casa digitada na volta" });
    });

    for (const ending of ["close", "lose"] as const) {
      test(`${ending}: another version and who leaves changed together: both are said, and the second takes the focus`, async ({ page }) => {
        const leaving_contact_ids = [bia.contact_id, caio.contact_id];
        const { sent, state } = await openSheet(page, ending, [{ version: 7, hold: { ...hold, leaving_contact_ids } }]);
        await leaveAndComeBack(page, state);
        await expect(changedNotice(page)).toHaveCount(1);
        await expect(page.locator(":focus")).toContainText("O que sai da imobiliária mudou.");
        await page.waitForTimeout(300);
        await expect(page.locator(":focus")).toContainText("O que sai da imobiliária mudou.");
        expect(sent).toHaveLength(0);
      });

      test(`${ending}: sent before leaving, and the reading on the way back already brings the end`, async ({ page }) => {
        const change = ending === "close" ? { closed_on: "2026-12-24", stage_id: closed } : { loss_reason: "price" as const, stage_id: lost };
        const { send, state } = await openSheet(page, ending, [{ ...change, version: 2, hold: null }]);
        const answer = Promise.withResolvers<void>();
        let sent = 0;
        await page.route(`**/api/deals/*/${ending}`, async (route) => {
          sent += 1;
          await answer.promise;
          await route.fulfill({ json: { data: { id, version: 2, stage_id: change.stage_id } } });
        });
        await send.click();
        await expect.poll(() => sent).toBe(1);
        await leaveAndComeBack(page, state);
        await expect.poll(() => state.reads).toBeGreaterThan(0);
        await page.waitForTimeout(300);
        await expect(sheet(page).getByText("O que sai da imobiliária mudou.")).toHaveCount(0);
        await expect(sheet(page)).toBeVisible();
        answer.resolve();
        await expect(page.getByText(ending === "close" ? /^Negócio fechado\./ : /^Negócio marcado como perdido\./)).toBeVisible();
        await expect(sheet(page)).toHaveCount(0);
        await expect(page.getByText("mudou em outro lugar")).toHaveCount(0);
        expect(sent).toBe(1);
      });

      for (const [status, code, view] of [[403, "forbidden", "/negocios"], [404, "not_found", "/negocios?ver=lista"]] as const) {
        test(`${ending} from ${view}: the deal answers ${status} on the way back, and nothing of it stays`, async ({ page }) => {
          await serve(page, ready);
          const state = { isRefused: false };
          const title = "Casa de título inventado";
          const card = { ...openDeal, ...ready, property_title: title, customer: bia, checklist: { done: 0, total: 0 }, held_until: hold.until };
          const list = (data: (typeof card)[]) => ({
            json: { data, meta: { page: 1, per_page: 20, total: data.length }, counts: dealCounts(data) },
          });
          await page.route(/\/api\/deals(\/board)?(\?|$)/, (route) => {
            const cards = state.isRefused ? [] : [card];
            if (!route.request().url().includes("/board")) return route.fulfill(list(cards));
            return route.fulfill({ json: { data: stages.map((stage) => ({ stage, deals: stage.id === card.stage_id ? cards : [], total: cards.length })) } });
          });
          await page.route(`**/api/deals/${id}`, (route) =>
            state.isRefused
              ? route.fulfill({ status, json: { error: { code, message: "x", field: null } } })
              : route.fulfill({ json: { data: { ...openDeal, ...ready, property_title: title } } }),
          );
          await open(page, view, 1280);
          await sendTo(page, ending === "close" ? "Fechado" : "Perdido");
          if (ending === "close") await sheet(page).getByLabel("Honorários em reais").fill("9100");
          else await sheet(page).getByRole("radio", { name: "Preço" }).click();
          await goTo(page, "/configuracoes/perfil");
          state.isRefused = true;
          await page.goBack();
          await expect(page.getByText("Este negócio não está mais disponível. O que você digitou não foi salvo.")).toHaveCount(1);
          await expect(sheet(page)).toHaveCount(0);
          await expect(page.getByText(bia.name)).toHaveCount(0);
          await expect(page.getByText(title)).toHaveCount(0);
        });
      }
    }

    for (const ending of ["close", "lose"] as const) {
      test(`${ending}: who leaves changed, and a failure of the next click takes the focus`, async ({ page }) => {
        const leaving_contact_ids = [bia.contact_id, caio.contact_id];
        const { send, state } = await openSheet(page, ending, [{ hold: { ...hold, leaving_contact_ids } }]);
        await leaveAndComeBack(page, state);
        const warning = sheet(page).getByText("O que sai da imobiliária mudou.");
        await expect(warning).toBeVisible();
        await page.route(`**/api/deals/*/${ending}`, (route) =>
          route.fulfill({ status: 500, json: { error: { code: "internal", message: "x", field: null } } }),
        );
        await send.click();
        await expect(sheet(page).locator("[data-slot=save-failure]")).toBeFocused();
        await page.waitForTimeout(300);
        await expect(sheet(page).locator("[data-slot=save-failure]")).toBeFocused();
        await expect(warning).toHaveCount(0);
      });
    }

    for (const ending of ["close", "lose"] as const) {
      for (const [what, reading] of [
        ["who leaves changed", { hold: { ...hold, leaving_contact_ids: [bia.contact_id, caio.contact_id] as string[] } }],
        ["another version arrived", { version: 7, property_title: "Casa de outro título" }],
        ["somebody ended the deal", { version: 7, closed_on: "2026-12-24", stage_id: closed }],
      ] as const) {
        test(`${ending}: ${what} while it was sent, and the sending failed`, async ({ page }) => {
          const { send, state } = await openSheet(page, ending, [reading]);
          const answer = Promise.withResolvers<void>();
          const sent: { version: number }[] = [];
          await page.route(`**/api/deals/*/${ending}`, async (route) => {
            sent.push(route.request().postDataJSON());
            if (sent.length === 1) await answer.promise;
            return route.fulfill({ status: 500, json: { error: { code: "internal", message: "x", field: null } } });
          });
          await send.click();
          await expect.poll(() => sent.length).toBe(1);
          await leaveAndComeBack(page, state);
          await expect.poll(() => state.reads).toBeGreaterThan(0);
          await page.waitForTimeout(500);
          const notice = what === "who leaves changed" ? sheet(page).getByText("O que sai da imobiliária mudou.") : changedNotice(page);
          await expect(notice).toHaveCount(0);
          answer.resolve();
          if (what === "somebody ended the deal") {
            const name = ending === "close" ? "Fechar negócio" : "Marcar negócio como perdido";
            await expect(page.getByText(`mudou em outro lugar. A página já mostra a versão atual. ${mayBeSaved(name)}`)).toHaveCount(1);
            await expect(page.getByText("O que você digitou não foi salvo.")).toHaveCount(0);
            await expect(sheet(page)).toHaveCount(0);
            return;
          }
          const failure = sheet(page).locator("[data-slot=save-failure]");
          await expect(notice).toBeVisible();
          await page.waitForTimeout(300);
          await expect(failure).toBeFocused();
          // Read after the failure, and not over it.
          await expect(sheet(page).getByRole("alert")).toHaveCount(1);
          await expect(sheet(page).getByRole("status").filter({ hasText: /mudou/ })).toHaveCount(1);
          await send.click();
          await expect.poll(() => sent.length).toBe(2);
          expect(sent[1]?.version).toBe(what === "another version arrived" ? 7 : 1);
        });
      }
    }

    for (const isSaved of [true, false]) {
      test(`close: the page of the deal answers 404 while it is sent, and the sending ${isSaved ? "works" : "fails"}`, async ({ page }) => {
        const { send } = await openSheet(page, "close", [{}]);
        const answer = Promise.withResolvers<void>();
        await page.route("**/api/deals/*/close", async (route) => {
          await answer.promise;
          if (!isSaved) return route.fulfill({ status: 500, json: { error: { code: "internal", message: "x", field: null } } });
          return route.fulfill({ json: { data: { id, version: 2, stage_id: closed } } });
        });
        await send.click();
        await goTo(page, "/configuracoes/perfil");
        await page.route(`**/api/deals/${id}`, (route) =>
          route.fulfill({ status: 404, json: { error: { code: "not_found", message: "x", field: null } } }),
        );
        await page.goBack();
        await expect(page.getByRole("heading", { name: "Não encontramos este negócio" })).toBeVisible();
        await expect(sheet(page)).toHaveCount(0);
        await expect(page.getByText(bia.name)).toHaveCount(0);
        // The sending says by itself what came of it.
        await expect(page.getByText(/não foi salvo|pode ter sido salvo/)).toHaveCount(0);
        answer.resolve();
        if (isSaved) await expect(page.getByText(/^Negócio fechado\./)).toBeVisible();
        else await expect(page.locator("[data-sonner-toast]")).toHaveCount(1);
        await expect(sheet(page)).toHaveCount(0);
      });
    }

    for (const from of ["the deal", "the board"] as const) {
      for (const what of ["who left", "the refusal"] as const) {
        for (const isSaved of [true, false]) {
          if (from === "the deal" && what === "the refusal") continue;
          test(`close from ${from}: ${what} arrives while it is sent, and the sending ${isSaved ? "works" : "fails"}`, async ({ page }) => {
            const start = { ...ready, parties: both };
            await serve(page, start);
            const state = { isAway: false, reads: 0 };
            const card = { ...openDeal, ...start, customer: bia, checklist: { done: 0, total: 0 }, held_until: hold.until };
            await page.route(/\/api\/deals\/board(\?|$)/, (route) => {
              const deals = (stage: string) => (stage === card.stage_id ? [card] : []);
              return route.fulfill({ json: { data: stages.map((stage) => ({ stage, deals: deals(stage.id), total: deals(stage.id).length })) } });
            });
            await page.route(`**/api/deals/${id}`, (route) => {
              state.reads += 1;
              if (!state.isAway) return route.fulfill({ json: { data: { ...openDeal, ...start } } });
              if (what === "the refusal") return route.fulfill({ status: 404, json: { error: { code: "not_found", message: "x", field: null } } });
              return route.fulfill({ json: { data: { ...openDeal, ...start, version: 2, parties: both.slice(0, 1) } } });
            });
            const answer = Promise.withResolvers<void>();
            let sent = 0;
            await page.route("**/api/deals/*/close", async (route) => {
              sent += 1;
              await answer.promise;
              if (!isSaved) return route.fulfill({ status: 500, json: { error: { code: "internal", message: "x", field: null } } });
              return route.fulfill({ json: { data: { id, version: 2, stage_id: closed } } });
            });
            await open(page, from === "the deal" ? `/negocios/${id}` : "/negocios", 1280);
            if (from === "the deal") await button(page, "Fechar negócio").click();
            else await sendTo(page, "Fechado");
            await sheet(page).getByLabel("Honorários em reais").fill("9100");
            await sheet(page).getByRole("button", { name: "Fechar negócio" }).click();
            await expect.poll(() => sent).toBe(1);
            await leaveAndComeBack(page, state);
            await expect.poll(() => state.reads).toBeGreaterThan(0);
            await page.waitForTimeout(500);
            await expect(sheet(page)).toBeVisible();
            // The customer was to leave with the ending: a deal that is gone takes the document away, with what it kept of them.
            const notice = page.getByText(
              what === "who left"
                ? "Um participante deste negócio mudou."
                : "Não encontramos este negócio. Ele pode já ter saído da imobiliária.",
            );
            await expect(notice).toHaveCount(0);
            await page.evaluate(() => document.documentElement.setAttribute("data-before", ""));
            answer.resolve();
            if (isSaved) await expect(page.getByText(/^Negócio fechado\./)).toBeVisible();
            else await expect(notice).toHaveCount(1);
            await expect(sheet(page)).toHaveCount(0);
            await page.waitForTimeout(300);
            if (isSaved) await expect(notice).toHaveCount(0);
            else if (what === "who left") await expect(notice).toContainText(mayBeSaved("Fechar negócio"));
            else {
              await expect(page.locator("html[data-before]")).toHaveCount(0);
              await expect(page.locator("[data-sonner-toast]")).toHaveCount(1);
            }
            expect(sent).toBe(1);
          });
        }
      }
    }

    test("close: a street typed for one city does not go with the version of another", async ({ page }) => {
      const start = { ...ready, hold: null, parties: both.slice(0, 1), missing: { deal: [], contacts: [{ contact_id: bia.contact_id, name: bia.name, fields: ["address" as const] }] } };
      const { sent, state } = await openSheet(page, "close", [{}], start);
      const read = { id: bia.contact_id, version: 1, contact_type: "person", name: bia.name, whatsapp: "+5562999990000", profiles: [], labels: [], first_contact_on: "2026-12-01", legal_basis: "pre_contract", zip_code: "74000000", number: "10", complement: "Casa", district: "Centro", city: "Goiânia", state: "GO" };
      let now: object = read;
      await page.route(`**/api/contacts/${bia.contact_id}`, (route) =>
        route.request().method() === "GET" ? route.fulfill({ json: { data: now } }) : route.fallback(),
      );
      await page.reload();
      await button(page, "Fechar negócio").click();
      const buyer = sheet(page).getByRole("form", { name: `Dados de ${bia.name}` });
      await buyer.getByLabel("Rua").fill("Rua Inventada");
      now = { ...read, version: 5, city: "Anápolis" };
      await leaveAndComeBack(page, state);
      await buyer.getByRole("button", { name: `Salvar dados de ${bia.name}` }).click();
      await expect.poll(() => sent.length).toBe(1);
      expect(sent[0]).toMatchObject({ path: "contact", body: { version: 1, street: "Rua Inventada" } });
    });

    test("lose: the reading of the sheet itself is refused while the board still has the card", async ({ page }) => {
      await serve(page, ready);
      const state = { isRefused: false };
      const card = { ...openDeal, ...ready, customer: bia, checklist: { done: 0, total: 0 }, held_until: hold.until };
      await page.route(/\/api\/deals\/board(\?|$)/, (route) => {
        const deals = (stage: string) => (stage === card.stage_id ? [card] : []);
        return route.fulfill({ json: { data: stages.map((stage) => ({ stage, deals: deals(stage.id), total: deals(stage.id).length })) } });
      });
      await page.route(`**/api/deals/${id}`, (route) =>
        state.isRefused
          ? route.fulfill({ status: 403, json: { error: { code: "forbidden", message: "x", field: null } } })
          : route.fulfill({ json: { data: { ...openDeal, ...ready } } }),
      );
      await open(page, "/negocios", 1280);
      await sendTo(page, "Perdido");
      await sheet(page).getByRole("radio", { name: "Preço" }).click();
      await goTo(page, "/configuracoes/perfil");
      state.isRefused = true;
      await page.goBack();
      await expect(page.getByText("Este negócio não está mais disponível. O que você digitou não foi salvo.")).toHaveCount(1);
      await expect(sheet(page)).toHaveCount(0);
    });

    for (const [what, label, typed] of [
      ["the percentage untouched", undefined, undefined],
      ["an amount typed", "Honorários em reais", "9100"],
    ] as const) {
      test(`close: another version with another value, ${what}`, async ({ page }) => {
        const fee = (amount_cents: number) => ({ typed: "percentage" as const, percentage: "3.0000", amount_cents });
        const { sent } = await serve(page, { ...ready, value_cents: 30_000_000, fee: fee(900_000) });
        let isAway = false;
        await page.route(`**/api/deals/${id}`, (route) => {
          const value_cents = isAway ? 40_000_000 : 30_000_000;
          const data = { ...openDeal, ...ready, version: isAway ? 7 : 1, value_cents, fee: fee(value_cents * 0.03) };
          return route.fulfill({ json: { data } });
        });
        await open(page, `/negocios/${id}`, 1280);
        await button(page, "Fechar negócio").click();
        await expect(sheet(page).getByLabel("Honorários em %")).toHaveValue("3");
        if (label) await sheet(page).getByLabel(label).fill(typed);
        await goTo(page, "/configuracoes/perfil");
        isAway = true;
        await page.goBack();
        await expect(changedNotice(page)).toBeVisible();
        await expect(sheet(page).getByLabel("Valor de venda em reais")).toHaveValue("400.000,00");
        if (typed) await expectFeeKept(page);
        else await expect(sheet(page).getByLabel("Honorários em reais")).toHaveValue("12.000,00");
        await expect(sheet(page).getByLabel("Honorários em %")).toHaveValue(typed ? "2,275" : "3");
        await sheet(page).getByRole("button", { name: "Fechar negócio" }).click();
        await expect.poll(() => sent.length).toBe(1);
        expect(sent[0]?.body).toMatchObject({
          version: 7,
          sale_value_cents: 40_000_000,
          fee: typed ? { amount_cents: 910_000 } : { percentage: expect.stringMatching(/^3(\.0*)?$/) },
        });
      });
    }

    for (const [what, now, version] of [
      ["still lacks what is sent", { version: 5, city: "Goiânia" }, 5],
      ["already has part of it", { version: 5, rg: { type: null, ending: "99" } }, 1],
      ["has another issuer of the RG", { version: 5, rg_issuer: "SSP DF" }, 1],
    ] as const) {
      test(`close: data of who buys, when the record ${what}, goes with version ${version}`, async ({ page }) => {
        const { sent, state } = await openSheet(page, "close", [{}], { ...ready, hold: null, parties: both.slice(0, 1), missing: { deal: [], contacts: [{ contact_id: bia.contact_id, name: bia.name, fields: ["rg"] }] } });
        const buyer = sheet(page).getByRole("form", { name: `Dados de ${bia.name}` });
        await buyer.getByLabel("RG", { exact: true }).fill("1234567");
        await page.route(`**/api/contacts/${bia.contact_id}`, async (route) => {
          if (route.request().method() !== "GET") return route.fallback();
          const read = { id: bia.contact_id, contact_type: "person", name: bia.name, whatsapp: "+5562999990000", profiles: [], labels: [], first_contact_on: "2026-12-01", legal_basis: "pre_contract" };
          return route.fulfill({ json: { data: { ...read, ...now } } });
        });
        await leaveAndComeBack(page, state);
        await buyer.getByRole("button", { name: `Salvar dados de ${bia.name}` }).click();
        await expect.poll(() => sent.length).toBe(1);
        expect(sent[0]).toMatchObject({ path: "contact", body: { version, rg: "1234567" } });
      });
    }

    test("close: a request to erase that appeared is said, with the focus", async ({ page }) => {
      const { sent, state } = await openSheet(page, "close", [{ erasure_request_ids: [uuid("e1")] }]);
      await leaveAndComeBack(page, state);
      await expect(page.locator(":focus")).toContainText("Este negócio mudou");
      await expect(sheet(page).getByText("Há um pedido para apagar os dados de quem participa deste negócio.")).toBeVisible();
      expect(sent).toHaveLength(0);
    });

    test("close: data of who buys waits for the customer to be read again", async ({ page }) => {
      const { sent, state } = await openSheet(page, "close", [{}], { ...ready, hold: null, parties: both.slice(0, 1), missing: { deal: [], contacts: [{ contact_id: bia.contact_id, name: bia.name, fields: ["rg"] }] } });
      const buyer = sheet(page).getByRole("form", { name: `Dados de ${bia.name}` });
      await buyer.getByLabel("RG", { exact: true }).fill("1234567");
      const answer = Promise.withResolvers<void>();
      await page.route(`**/api/contacts/${bia.contact_id}`, async (route) => {
        if (route.request().method() === "GET") await answer.promise;
        return route.fallback();
      });
      await leaveAndComeBack(page, state);
      await expect(buyer.getByRole("button", { name: "Verificando…" })).toHaveAttribute("aria-disabled", "true");
      await expect(buyer.getByLabel("RG", { exact: true })).toHaveValue("1234567");
      await buyer.getByLabel("RG", { exact: true }).press("Enter");
      expect(sent).toHaveLength(0);
      answer.resolve();
      await buyer.getByRole("button", { name: `Salvar dados de ${bia.name}` }).click();
      await expect.poll(() => sent.map(({ path }) => path)).toEqual(["contact"]);
    });

    for (const ending of ["close", "lose"] as const) {
      test(`${ending}: another version read with the sheet in sight does not go with the click`, async ({ page }) => {
        const { sent, send, state } = await openSheet(page, ending, [{ version: 7, property_title: "Casa de outro título" }]);
        Object.assign(state, { isAway: true, reads: 0 });
        await page.evaluate(() => window.dispatchEvent(new Event("visibilitychange")));
        await expect.poll(() => state.reads).toBeGreaterThan(0);
        await page.waitForTimeout(300);
        await send.click();
        await expect.poll(() => sent.length).toBe(1);
        expect(sent[0]).toMatchObject({ body: { version: 1 } });
      });
    }

    test("lose without a hold: does not wait nor read, and sends the version of the opening", async ({ page }) => {
      const { sent } = await serve(page);
      await open(page, "/negocios", 1280);
      await sendTo(page, "Perdido");
      await sheet(page).getByRole("radio", { name: "Preço" }).click();
      let reads = 0;
      await page.route(`**/api/deals/${id}`, (route) => {
        reads += 1;
        return route.fulfill({ json: { data: { ...openDeal, version: 9 } } });
      });
      await leaveAndReturn(page, "/negocios");
      await expect(sheet(page).getByRole("button", { name: "Verificando…" })).toHaveCount(0);
      await button(page, "Marcar como perdido").click();
      await expect.poll(() => sent.length).toBe(1);
      expect(sent[0]?.body).toMatchObject({ version: 1 });
      expect(reads).toBe(0);
    });
  });
});
