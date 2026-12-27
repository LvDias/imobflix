import type { Page } from "@playwright/test";
import type { components } from "../lib/api/schema";
import { developmentSummary, inventado, twoBedrooms } from "../features/properties/developments/test-support";
import { expectAccessible } from "./axe";
import { expectInReach, expectNothingLost, largeText } from "./large-text";
import { expectInPlace, middleSizes } from "./middle-sizes";
import { openRecordRows } from "./record-rows";
import { expect, owner, test } from "./test";
import { xlsxOf } from "../test/spreadsheet";

test.beforeEach(({ context }) => openRecordRows(context));

type Schemas = components["schemas"];

const permissions = [...(owner.workspace?.permissions ?? []), "property:read", "property:write", "property:manage"];
const longName = "Residencial Inventado das Palmeiras Imperiais do Setor Bueno";
const longPlan = "Planta com nome comprido ".repeat(5).slice(0, 120).trim();
const picture = `data:image/svg+xml,${encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="640" height="480"><rect width="640" height="480" fill="#7aa"/></svg>')}`;
const photo = (n: number, status: Schemas["PropertyPhotoDto"]["status"], caption: string | null = null) => ({
  id: `0193e0a0-0000-7000-8000-00000000f0${String(n).padStart(2, "0")}`,
  status,
  caption,
  is_cover: n === 1,
  created_at: "2026-12-20T15:00:00Z",
  versions: status === "ready" ? [{ width: 640, height: 480, url: picture }] : [],
});
const album = (photos: unknown[]) => ({ data: photos, meta: { version: 1 } });
const priceList: Schemas["PriceListDetailDto"] = {
  id: "0193e0a0-0000-7000-8000-0000000000b1",
  starts_on: "2026-11-01",
  ends_on: "2026-11-30",
  state: "expired",
  can_remove: false,
  saved_at: "2026-11-01T15:00:00Z",
  saved_by: null,
  catalog_version: 1,
  prices: [
    {
      floor_plan_id: twoBedrooms.id,
      floor_plan_name: longPlan,
      is_floor_plan_removed: false,
      price_cents: 99_999_999_999,
      down_payment_cents: 9_999_999_999,
      installment_cents: 999_999_999,
    },
  ],
};
const record: Schemas["DevelopmentDto"] = {
  ...inventado,
  name: longName,
  registration_number: null,
  is_delivery_overdue: true,
  floor_plans: [
    { ...twoBedrooms, name: longPlan, price: priceList.prices[0], photos_count: 5 },
    { ...twoBedrooms, id: "0193e0a0-0000-7000-8000-0000000000a2", name: "Loja", category: "store", availability: "few_units", price: null },
  ],
  price_list: priceList,
  price_lists_count: 1,
  missing: ["registration", "address", "photos", "description"],
};
const list = [
  developmentSummary({ name: longName, price_list_state: "expired" }),
  developmentSummary({ id: "0193e0a0-0000-7000-8000-0000000000e2", name: "Loteamento Fictício", works: null, delivery_month: null, area_range: null, bedrooms_range: null, lowest_price_cents: null }),
];

const developerFile: Schemas["DevelopmentFileDto"] = {
  id: "0193e0a0-0000-7000-8000-0000000000f1",
  kind: "book",
  file_name: `${"book-do-residencial-inventado-".repeat(4)}.pdf`,
  content_type: "application/pdf",
  size_bytes: 20 * 1024 * 1024,
  created_at: "2026-12-20T15:00:00Z",
};

async function serve(page: Page, enabled = true) {
  await page.route("**/api/me", (route) =>
    route.fulfill({
      json: {
        data: {
          ...owner,
          properties_enabled: true,
          can_register_properties: true,
          developments_enabled: enabled,
          workspace: { ...owner.workspace, permissions },
        },
      },
    }),
  );
  const creci = { number: null, state: null, type: null, status: null };
  await page.route("**/api/profile", (route) => route.fulfill({ json: { data: { public: { professional_name: null, creci } } } }));
  const asked: string[] = [];
  const rows = (data: unknown[]) => ({ data, meta: { page: 1, per_page: 20, total: data.length } });
  const answers: Record<string, unknown> = {
    "/api/developments": rows(list),
    "/api/developments/places": { data: [{ state: "GO", city: "Goiânia", districts: ["Setor Bueno"] }] },
    "/api/developments/removed": rows([
      { ...record, developer_name: record.developer.name, removed_at: "2026-12-20T15:00:00Z", removed_by: null },
    ]),
    "/api/developers": rows([record.developer]),
    [`/api/developments/${record.id}`]: { data: record },
    [`/api/developments/${record.id}/price-lists`]: rows([priceList]),
    [`/api/developments/${record.id}/price-lists/${priceList.id}`]: { data: priceList },
    [`/api/developments/${record.id}/price-lists/${priceList.id}/changes`]: rows([]),
    [`/api/developments/${record.id}/photos`]: album([
      photo(1, "ready", "Perspectiva da fachada, imagem ilustrativa"),
      photo(2, "failed"),
      photo(3, "preparing"),
    ]),
    [`/api/developments/${record.id}/floor-plans/${twoBedrooms.id}/photos`]: album(
      [1, 2, 3, 4, 5].map((n) => photo(n + 10, "ready", n === 2 ? "a".repeat(120) : null)),
    ),
    [`/api/developments/${record.id}/files`]: { data: [developerFile, { ...developerFile, id: "0193e0a0-0000-7000-8000-0000000000f2", kind: "price_list", file_name: "tabela.pdf" }] },
    [`/api/developments/${record.id}/history`]: rows([
      { kind: "registered", changed_at: record.created_at, changed_by: { name: "Ana Exemplo" } },
    ]),
  };
  await page.route(/\/api\/develop(ments|ers)/, (route) => {
    const path = new URL(route.request().url()).pathname;
    asked.push(path);
    if (route.request().method() !== "GET" || !answers[path]) {
      return route.fulfill({ status: 404, json: { error: { code: "not_found", field: null, message: "Não encontrado." } } });
    }
    return route.fulfill({ json: answers[path] });
  });
  return asked;
}

for (const width of [320, 360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`the developments have no axe violations, ${width}px ${colorScheme}`, async ({ page }) => {
      await serve(page);
      await page.setViewportSize({ width, height: 800 });
      await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      await page.goto("/imoveis/empreendimentos");
      const card = page.getByRole("link", { name: longName });
      await expect(card).toBeVisible();
      await expect(page.getByRole("link", { name: "Empreendimentos", exact: true })).toHaveAttribute("aria-current", "page");
      await expectAccessible(page, width);

      await page.getByRole("button", { name: "Cadastrar empreendimento" }).click();
      const sheet = page.getByRole("dialog", { name: "Cadastrar empreendimento" });
      await sheet.getByRole("button", { name: "Salvar" }).click();
      await expect(sheet.getByText("Informe a construtora.")).toBeVisible();
      await expectAccessible(page, width);
      await sheet.getByRole("button", { name: "Cancelar" }).click();
      await expect(sheet).toBeHidden();

      await card.click();
      await expect(page.getByRole("heading", { level: 1, name: longName })).toBeVisible();
      await expect(page.getByText("Empreendimento cadastrado")).toBeVisible();
      await expectAccessible(page, width);
      await page.getByRole("button", { name: "Fechar tudo" }).click();
      await expect(page.getByText("Empreendimento cadastrado")).toBeHidden();
      await expectAccessible(page, width);
      await page.getByRole("button", { name: "Abrir tudo" }).click();
      await page.getByRole("button", { name: "Editar Dados do empreendimento" }).click();
      const data = page.getByRole("dialog", { name: "Editar Dados do empreendimento" });
      await data.getByLabel("Construtora").fill("Construtora Modelo");
      await expect(data.getByRole("button", { name: "Mudar o nome em todos" })).toBeVisible();
      await expectAccessible(page, width);

      await data.getByRole("button", { name: "Cancelar" }).click();
      await page.getByRole("button", { name: "Descartar" }).click();
      await expect(data).toBeHidden();
      await page.getByRole("button", { name: "Mais ações Loja" }).click();
      await expectAccessible(page, width);
      await page.getByRole("button", { name: "Editar Loja" }).click();
      await expect(page.getByRole("dialog", { name: "Editar planta" }).getByLabel("Salas")).toBeVisible();
      await expectAccessible(page, width);

      await page.keyboard.press("Escape");

      const plans = page.getByRole("region", { name: "Plantas e preços" });
      await plans.getByRole("button", { name: "Nova tabela" }).click();
      const newList = page.getByRole("dialog", { name: "Nova tabela" });
      await newList.getByLabel("Preço").first().fill("610000");
      await newList.getByRole("button", { name: "Salvar tabela" }).click();
      await expect(newList.getByText("Informe a partir de quando a tabela vale.")).toBeVisible();
      await expectAccessible(page, width);
      await newList.getByRole("button", { name: "Cancelar" }).click();
      await page.getByRole("button", { name: "Descartar" }).click();
      await expect(newList).toBeHidden();
      await plans.getByRole("button", { name: "Todas as tabelas (1)" }).click();
      const all = page.getByRole("dialog", { name: "Todas as tabelas" });
      await all.getByRole("button", { name: "Preços da tabela de 01/11/2026" }).click();
      await expect(all.getByText("R$ 999.999.999,99")).toBeVisible();
      await expectAccessible(page, width);

      await page.keyboard.press("Escape");
      await expect(all).toBeHidden();

      await plans.getByRole("button", { name: `Mais ações ${longPlan}` }).click();
      await plans.getByRole("button", { name: "Imagens (5)" }).click();
      const images = page.getByRole("dialog", { name: `Imagens da planta ${longPlan}` });
      await expect(images.getByRole("listitem", { name: "Imagem 5 de 5" })).toBeVisible();
      await expect(images.getByText("Já são 5 imagens nesta planta.")).toBeVisible();
      await expectAccessible(page, width);

      await page.goto("/imoveis/empreendimentos/removidos");
      await expect(page.getByText(longName).first()).toBeVisible();
      await expectAccessible(page, width);
    });
  }
}

test("without the key the address shows nothing and asks for nothing", async ({ page }) => {
  const asked = await serve(page, false);
  await page.goto("/imoveis/empreendimentos");
  await expect(page.getByRole("heading", { level: 1, name: "Página não encontrada" })).toBeVisible();
  expect(asked).toEqual([]);
});

test("a floor plan is added and removed with the keyboard alone", async ({ page }) => {
  await serve(page);
  const plan = { ...twoBedrooms, name: "Studio" };
  let plans: Schemas["FloorPlanDto"][] = [];
  await page.route(`**/api/developments/${record.id}`, (route) =>
    route.fulfill({ json: { data: { ...record, floor_plans: plans, price_list: null, price_lists_count: 0 } } }),
  );
  await page.route(`**/api/developments/${record.id}/floor-plans**`, (route) => {
    plans = [plan];
    return route.fulfill({ status: 201, json: { data: plan } });
  });
  await page.route(`**/api/developments/${record.id}/floor-plans/${plan.id}?*`, (route) => {
    plans = [];
    return route.fulfill({ status: 204 });
  });
  await page.goto(`/imoveis/empreendimentos/${record.id}`);
  const add = page.getByRole("button", { name: "Adicionar planta" });
  await add.press("Enter");
  const sheet = page.getByRole("dialog", { name: "Adicionar planta" });
  await sheet.getByLabel("Nome da planta").press("S");
  await page.keyboard.type("tudio");
  await page.keyboard.press("Enter");
  await expect(sheet).toBeHidden();
  await expect(page.getByRole("heading", { level: 3, name: "Studio" })).toBeFocused();
  await page.getByRole("button", { name: "Mais ações Studio" }).press("Enter");
  await page.getByRole("button", { name: "Remover Studio" }).press("Enter");
  await page.getByRole("alertdialog").getByRole("button", { name: "Remover" }).press("Enter");
  await expect(page.getByText("Nenhuma planta ainda.")).toBeVisible();
  await expect(page.getByRole("heading", { level: 2, name: "Plantas e preços" })).toBeFocused();
});

for (const height of [800, 500]) {
  test(`what changed in the prices stays in sight from the first field to the last, at 360x${height}`, async ({ page }) => {
    await serve(page);
    await page.setViewportSize({ width: 360, height });
    await page.goto(`/imoveis/empreendimentos/${record.id}`);
    await page.getByRole("region", { name: "Plantas e preços" }).getByRole("button", { name: "Nova tabela" }).click();
    const sheet = page.getByRole("dialog", { name: "Nova tabela" });
    const prices = sheet.getByRole("textbox", { name: /^Preço/ });
    const footer = sheet.locator("[data-slot=form-sheet-footer]");
    await prices.first().fill("610000");
    const count = sheet.getByText("Mudou 1 preço. 1 planta sem preço.");
    for (const field of [sheet.getByLabel("Vale a partir de"), prices.first(), sheet.getByLabel("Parcela por mês (opcional)").last()]) {
      await field.focus();
      await expect(count).toBeInViewport({ ratio: 1 });
      const [text, under, focused] = [await count.boundingBox(), await footer.boundingBox(), await field.boundingBox()];
      expect(text!.y + text!.height).toBeLessThanOrEqual(under!.y + 1);
      expect(focused!.y + focused!.height).toBeLessThanOrEqual(text!.y + 1);
    }
  });
}

for (const width of [320, 360, 1280]) {
  test(`a floor plan is sent with nothing of the notes nor of the expired price, ${width}px`, async ({ page }) => {
    await serve(page);
    await page.setViewportSize({ width, height: 800 });
    await page.goto(`/imoveis/empreendimentos/${record.id}`);
    const send = page.getByRole("link", { name: `Enviar no WhatsApp: ${longPlan} (abre em nova aba)` });
    await expect(send).toBeVisible();
    await expectInReach(send);
    expect((await send.boundingBox())!.height).toBeGreaterThanOrEqual(width < 768 ? 44 : 36);
    const address = new URL((await send.getAttribute("href"))!);
    expect(address.origin + address.pathname).toBe("https://wa.me/");
    const text = address.searchParams.get("text")!;
    expect(text).toContain(`Apartamento de 2 quartos, ${longName}, Setor Bueno, Goiânia.`);
    for (const kept of [longPlan, record.developer.name, record.private_notes!, "R$"]) expect(text).not.toContain(kept);
    await expect(send).toHaveAccessibleDescription(/sem o registro de incorporação.* a tabela venceu em 30\/11\/2026\..* sem o seu CRECI/);
    await expect(page.getByText("Antes de enviar uma planta no WhatsApp")).toHaveCount(1);
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
  });
}

for (const touch of ["click", "Enter", "middle"] as const) {
  test(`the list ends with the page open: ${touch} opens WhatsApp without the expired price`, async ({ page, context }) => {
    await page.clock.setFixedTime(new Date("2027-01-31T15:00:00Z"));
    await serve(page);
    const price_list = { ...record.price_list!, starts_on: "2027-01-01", ends_on: "2027-01-31", state: "in_force" as const };
    await page.route(`**/api/developments/${record.id}`, (route) => route.fulfill({ json: { data: { ...record, price_list, next_price_list: null } } }));
    await context.route("https://wa.me/**", (route) => route.fulfill({ contentType: "text/html", body: "" }));
    await page.goto(`/imoveis/empreendimentos/${record.id}`);
    const send = page.getByRole("link", { name: `Enviar no WhatsApp: ${longPlan} (abre em nova aba)` });
    await expect(send).toHaveAttribute("href", /R%24/);

    await page.clock.setFixedTime(new Date("2027-02-01T03:00:00Z"));
    await expect(send).toHaveAttribute("href", /R%24/);
    const opened = context.waitForEvent("page");
    if (touch === "Enter") await send.press("Enter");
    else await send.click({ button: touch === "middle" ? "middle" : "left" });
    const sent = await opened;
    await sent.waitForURL(/wa\.me/);
    const text = new URL(sent.url()).searchParams.get("text")!;
    expect(text).toContain(longName);
    expect(text).not.toContain("R$");
    await expect(send).toHaveAccessibleDescription(/a tabela venceu em 31\/01\/2027/);
  });
}

for (const way of ["dragged", "held on a phone"] as const) {
  test(`the day turns with the page on the screen: the link ${way} has no expired price`, async ({ browser, browserName, baseURL }) => {
    const isPhone = way === "held on a phone";
    test.skip(isPhone && browserName !== "chromium", "only Chromium lets a test touch and hold");
    const context = await browser.newContext({ baseURL, ...(isPhone && { viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true }) });
    const page = await context.newPage();
    await page.clock.install({ time: new Date("2027-02-01T02:50:00Z") });
    await serve(page);
    const price_list = { ...record.price_list!, starts_on: "2027-01-01", ends_on: "2027-01-31", state: "in_force" as const };
    await page.route(`**/api/developments/${record.id}`, (route) => route.fulfill({ json: { data: { ...record, price_list, next_price_list: null } } }));
    await page.goto(`/imoveis/empreendimentos/${record.id}`);
    const send = page.getByRole("link", { name: `Enviar no WhatsApp: ${longPlan} (abre em nova aba)` });
    await expect(send).toHaveAttribute("href", /R%24/);
    await send.scrollIntoViewIfNeeded();
    // What the browser takes at the start of the gesture, before any code of the page hears of it.
    await page.evaluate(() => {
      const seen = window as unknown as { taken?: string };
      window.addEventListener("touchstart", (event) => (seen.taken = (event.target as Element).closest("a")?.href), { capture: true, once: true });
      window.addEventListener("dragstart", (event) => (seen.taken = event.dataTransfer?.getData("text/uri-list")), { capture: true, once: true });
    });

    await page.clock.runFor("10:01");
    // The notice appears above the plans, so where the link is now is only known after it.
    await expect(send).toHaveAccessibleDescription(/a tabela venceu em 31\/01\/2027/);
    const box = (await send.boundingBox())!;
    const [x, y] = [box.x + box.width / 2, box.y + box.height / 2];
    if (isPhone) {
      const phone = await context.newCDPSession(page);
      await phone.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x, y }] });
    } else {
      await page.mouse.move(x, y);
      await page.mouse.down();
      await page.mouse.move(x + 40, y + 40, { steps: 5 });
    }
    const taken = () => page.evaluate(() => (window as unknown as { taken?: string }).taken);
    await expect.poll(taken).toMatch(/^https:\/\/wa\.me\//);
    const text = new URL((await taken())!).searchParams.get("text")!;
    expect(text).toContain(longName);
    expect(text).not.toContain("R$");
    await context.close();
  });
}

test("a file of the developer is sent and removed with the keyboard alone", async ({ page }) => {
  await serve(page);
  let files: Schemas["DevelopmentFileDto"][] = [];
  const at = `**/api/developments/${record.id}/files`;
  await page.route(`${at}?kind=book`, (route) => {
    files = [{ ...developerFile, file_name: "book.pdf" }];
    return route.fulfill({ status: 201, json: { data: files[0] } });
  });
  await page.route(at, (route) => route.fulfill({ json: { data: files } }));
  await page.route(`${at}/${developerFile.id}`, (route) => {
    files = [];
    return route.fulfill({ status: 204 });
  });
  await page.goto(`/imoveis/empreendimentos/${record.id}`);
  const area = page.getByRole("region", { name: "Arquivos", exact: true });
  await expect(area.getByText("Nenhum arquivo.")).toBeVisible();
  await area.getByLabel("Tipo do documento").selectOption("Book");
  const [chooser] = await Promise.all([
    page.waitForEvent("filechooser"),
    area.getByRole("button", { name: "Escolher arquivo" }).press("Enter"),
  ]);
  await chooser.setFiles({ name: "book.pdf", mimeType: "application/pdf", buffer: Buffer.from("%PDF-1.7") });
  await area.getByRole("button", { name: "Remover book.pdf" }).press("Enter");
  await page.getByRole("alertdialog").getByRole("button", { name: "Remover" }).press("Enter");
  await expect(area.getByText("Nenhum arquivo.")).toBeVisible();
  await expect(area.getByRole("heading", { name: "Arquivos", exact: true })).toBeFocused();
});

test("the new price list fits beside the page at 768 px", async ({ page }) => {
  await serve(page);
  await page.setViewportSize({ width: 768, height: 800 });
  await page.goto(`/imoveis/empreendimentos/${record.id}`);
  await page
    .getByRole("region", { name: "Plantas e preços" })
    .getByRole("button", { name: "Nova tabela" })
    .click();
  const sheet = page.getByRole("dialog", { name: "Nova tabela" });
  const [price, down] = [sheet.getByLabel("Preço").first(), sheet.getByLabel("Entrada (opcional)").first()];
  await expect(price).toHaveValue("999.999.999,99");
  await expectAccessible(page, 768);
  const [above, below] = [await price.boundingBox(), await down.boundingBox()];
  expect(below!.y).toBeGreaterThan(above!.y + above!.height);
});

for (const { name, more, open, field, text } of [
  { name: "Nova tabela", open: /^Nova tabela/, field: /^Preço/, text: "610.000,00" },
  { name: "Editar planta", more: "Mais ações Loja", open: "Editar Loja", field: "Nome da planta", text: "Loja da esquina" },
]) {
  test(`${name}: what was typed is there after more minutes than the cache keeps`, async ({ page }) => {
    await page.clock.install();
    await serve(page);
    await page.goto("/imoveis/empreendimentos");
    await page.getByRole("link", { name: longName }).click();
    const plans = page.getByRole("region", { name: "Plantas e preços" });
    if (more) await plans.getByRole("button", { name: more }).click();
    await plans.getByRole("button", { name: open }).click();
    const box = page.getByRole("dialog", { name }).getByRole("textbox", { name: field }).first();
    // The cursor stays in the field: leaving it is part of what must not erase the text.
    await box.fill(text);
    await page.goBack();
    await expect(page.getByRole("heading", { level: 1, name: "Imóveis" })).toBeVisible();
    await page.clock.runFor(6 * 60_000);
    await page.goForward();
    await expect(box).toHaveValue(text);
    await page.clock.runFor(1_000);
    await expect(box).toHaveValue(text);
  });
}

test("nothing of the developments is lost with the text of the browser at 200%, at 320px", async ({ page }) => {
  await largeText(page);
  await serve(page);
  await page.goto("/imoveis/empreendimentos");
  const card = page.getByRole("link", { name: longName });
  await expect(card).toBeVisible();
  await expectNothingLost(page);
  await page.getByRole("button", { name: "Cadastrar empreendimento" }).click();
  const adding = page.getByRole("dialog", { name: "Cadastrar empreendimento" });
  await adding.getByRole("button", { name: "Salvar" }).click();
  await expect(adding.getByText("Informe a construtora.")).toBeVisible();
  await expectNothingLost(page, adding.getByRole("button", { name: "Salvar" }));

  await page.goto(`/imoveis/empreendimentos/${record.id}`);
  await expect(page.getByText("Empreendimento cadastrado")).toBeVisible();
  await expectNothingLost(page);
  const plans = page.getByRole("region", { name: "Plantas e preços" });
  await plans.getByRole("button", { name: "Nova tabela" }).click();
  const list = page.getByRole("dialog", { name: "Nova tabela" });
  await expect(list.getByLabel("Preço").first()).toBeVisible();
  await expectNothingLost(page, list.getByRole("button", { name: "Salvar tabela" }));
  await list.getByRole("button", { name: "Cancelar" }).click();
  await expect(list).toBeHidden();
  await plans.getByRole("button", { name: "Mais ações Loja" }).click();
  await plans.getByRole("button", { name: `Mais ações ${longPlan}` }).click();
  await expectNothingLost(page);
  await plans.getByRole("button", { name: "Remover Loja" }).click();
  const question = page.getByRole("alertdialog", { name: "Remover a planta Loja?" });
  await expect(question).toBeVisible();
  await expectNothingLost(page, question.getByRole("button", { name: "Remover" }));
  await question.getByRole("button", { name: "Cancelar" }).click();
  await plans.getByRole("button", { name: "Imagens (5)" }).click();
  await expect(page.getByRole("listitem", { name: "Imagem 5 de 5" })).toBeVisible();
  await expectNothingLost(page);

  await page.goto("/imoveis/empreendimentos/removidos");
  await expect(page.getByText(longName).first()).toBeVisible();
  await expectNothingLost(page);
});

const manyPlans = Array.from({ length: 100 }, (_, index) => {
  const id = `0193e0a0-0000-7000-8000-000000001${String(index).padStart(3, "0")}`;
  const price = { price_cents: 50_000_000 + index, down_payment_cents: 5_000_000, installment_cents: 250_000 };
  return { ...twoBedrooms, id, name: `Planta ${index + 1}`, price };
});
const longList: Schemas["PriceListDetailDto"] = {
  ...priceList,
  starts_on: "2026-12-01",
  ends_on: null,
  state: "in_force",
  prices: manyPlans.map(({ id, name, price }) => ({ floor_plan_id: id, floor_plan_name: name, is_floor_plan_removed: false, ...price })),
};

async function serveMany(page: Page) {
  await serve(page);
  const sent: Schemas["SavePriceListBody"][] = [];
  const at = `**/api/developments/${record.id}`;
  await page.route(at, (route) => route.fulfill({ json: { data: { ...record, floor_plans: manyPlans, price_list: longList } } }));
  await page.route(`${at}/price-lists/${longList.id}`, (route) => route.fulfill({ json: { data: longList } }));
  await page.route(`${at}/price-lists`, (route) => {
    if (route.request().method() !== "POST") return route.fallback();
    sent.push(route.request().postDataJSON());
    return route.fulfill({ status: 201, json: { data: { ...longList, starts_on: "2027-02-01", state: "waiting" } } });
  });
  await page.goto(`/imoveis/empreendimentos/${record.id}`);
  return sent;
}

for (const width of [320, 360, 1280]) {
  test(`100 prices are adjusted at once, seen before and after, and saved, ${width}px`, async ({ page }) => {
    test.slow();
    await page.setViewportSize({ width, height: 800 });
    await page.emulateMedia({ reducedMotion: "reduce" });
    const sent = await serveMany(page);
    await page.getByRole("button", { name: "Nova tabela" }).click();
    const sheet = page.getByRole("dialog", { name: "Nova tabela" });
    const line = sheet.getByRole("button", { name: /^Reajustar por percentual/ });
    await line.click();
    await sheet.getByRole("button", { name: "Aplicar nos preços" }).click();
    await expect(sheet.getByText("Use até 4 casas decimais, como 4,82.")).toBeVisible();
    await sheet.getByLabel("Reajuste (%)").fill("3");
    const first = sheet.getByRole("checkbox", { name: "Planta 1 Antes: R$ 500.000,00 Depois: R$ 515.000,00", exact: true });
    await expect(first).toBeChecked();
    await expectAccessible(page, width);
    await first.click();
    await sheet.getByRole("button", { name: "Aplicar nos preços" }).click();
    await expect(sheet.getByText("Reajuste de 3% aplicado em 99 plantas. Falta salvar a tabela.")).toBeVisible();
    await expect(line).toBeFocused();
    await expect(sheet.getByRole("button", { name: "Desfazer reajuste" })).toBeVisible();
    await expect(sheet.getByText("Mudaram 99 preços.")).toBeVisible();
    await expectAccessible(page, width);
    await sheet.getByLabel("Vale a partir de").fill("2027-02-01");
    await sheet.getByRole("button", { name: "Salvar tabela" }).click();
    await expect(page.getByText("Tabela salva. Ela entra em 01/02/2027.")).toBeVisible();
    expect(sent).toHaveLength(1);
    expect(sent[0].prices.map(({ price_cents }) => price_cents)).toEqual(
      manyPlans.map(({ price }, index) => (index === 0 ? price.price_cents : Math.floor((price.price_cents * 103 + 50) / 100))),
    );
  });

  test(`installments are simulated from an expired list, with its notice, ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 });
    await page.emulateMedia({ reducedMotion: "reduce" });
    await serve(page);
    const writes: string[] = [];
    page.on("request", (request) => {
      if (request.method() !== "GET" && request.url().includes("/api/develop")) writes.push(request.url());
    });
    await page.goto(`/imoveis/empreendimentos/${record.id}`);
    await page.getByRole("button", { name: `Mais ações ${longPlan}` }).click();
    const opener = page.getByRole("button", { name: `Simular parcelas ${longPlan}` });
    await opener.click();
    const sheet = page.getByRole("dialog", { name: `Simular parcelas: ${longPlan}` });
    await expect(sheet.getByText("Tabela vencida em 30/11/2026. Confirme com a construtora.")).toBeVisible();
    await expect(sheet.getByText(/^É só uma simulação/)).toBeVisible();
    await sheet.getByRole("button", { name: "Simular" }).click();
    await expect(sheet.getByText("Informe de 1 a 600 parcelas.")).toBeVisible();
    await expectAccessible(page, width);
    await sheet.getByLabel("Parcela por mês (opcional)").fill("");
    await sheet.getByLabel("Quantas parcelas").fill("7");
    await sheet.getByRole("button", { name: "Simular" }).click();
    await expect(sheet.getByText("6 de R$ 128.571.428,57 e a última de R$ 128.571.428,58")).toBeVisible();
    await expectAccessible(page, width);
    await page.keyboard.press("Escape");
    await expect(sheet).toBeHidden();
    await expect(opener).toBeFocused();
    expect(writes).toEqual([]);
  });
}

test("prices are adjusted and undone, and installments simulated, with the keyboard alone", async ({ page }) => {
  await serve(page);
  await page.goto(`/imoveis/empreendimentos/${record.id}`);
  await page.getByRole("button", { name: "Nova tabela" }).press("Enter");
  const list = page.getByRole("dialog", { name: "Nova tabela" });
  const line = list.getByRole("button", { name: /^Reajustar por percentual/ });
  await line.press("Enter");
  await page.keyboard.press("Tab");
  await expect(list.getByLabel("Reajuste (%)")).toBeFocused();
  await page.keyboard.type("-10");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Space");
  await expect(list.getByRole("checkbox", { name: "Reajustar também a entrada e a parcela" })).toBeChecked();
  // "Desmarcar todas", the floor plan, and the button that applies.
  for (let press = 0; press < 3; press += 1) await page.keyboard.press("Tab");
  await expect(list.getByRole("button", { name: "Aplicar nos preços" })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(line).toBeFocused();
  await expect(list.getByLabel("Preço").first()).toHaveValue("899.999.999,99");
  await expect(list.getByLabel("Entrada (opcional)").first()).toHaveValue("89.999.999,99");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await expect(line).toBeFocused();
  await expect(list.getByLabel("Preço").first()).toHaveValue("999.999.999,99");
  await page.keyboard.press("Escape");
  await expect(list).toBeHidden();

  await page.getByRole("button", { name: `Mais ações ${longPlan}` }).press("Enter");
  await page.getByRole("button", { name: `Simular parcelas ${longPlan}` }).press("Enter");
  const simulation = page.getByRole("dialog", { name: `Simular parcelas: ${longPlan}` });
  await simulation.getByLabel("Quantas parcelas").press("1");
  await page.keyboard.type("0");
  await page.keyboard.press("Enter");
  await expect(simulation.getByText("10 de R$ 9.999.999,99", { exact: true })).toBeVisible();
  await expect(simulation.getByText("R$ 800.000.000,10", { exact: true })).toBeVisible();
});

test("the adjustment and the simulation fit with the text of the browser at 200%, at 320px", async ({ page }) => {
  await largeText(page);
  await serve(page);
  await page.goto(`/imoveis/empreendimentos/${record.id}`);
  await page.getByRole("button", { name: "Nova tabela" }).click();
  const list = page.getByRole("dialog", { name: "Nova tabela" });
  await list.getByRole("button", { name: /^Reajustar por percentual/ }).click();
  await list.getByRole("checkbox", { name: "Reajustar também a entrada e a parcela" }).click();
  await list.getByLabel("Reajuste (%)").fill("3");
  await expect(list.getByText("Depois: R$ 1.029.999.999,99")).toBeVisible();
  await expectNothingLost(page, list.getByRole("button", { name: "Aplicar nos preços" }));
  await list.getByRole("button", { name: "Aplicar nos preços" }).click();
  await expectNothingLost(page, list.getByRole("button", { name: "Desfazer reajuste" }));
  await list.getByRole("button", { name: "Cancelar" }).click();
  await page.getByRole("button", { name: "Descartar" }).click();
  await expect(list).toBeHidden();

  await page.getByRole("button", { name: `Mais ações ${longPlan}` }).click();
  await page.getByRole("button", { name: `Simular parcelas ${longPlan}` }).click();
  const simulation = page.getByRole("dialog", { name: `Simular parcelas: ${longPlan}` });
  await simulation.getByLabel("Quantas parcelas").fill("10");
  await simulation.getByRole("button", { name: "Simular" }).click();
  await expect(simulation.getByText("10 de R$ 9.999.999,99", { exact: true })).toBeVisible();
  await expectNothingLost(page, simulation.getByRole("button", { name: "Simular" }));
});

function spreadsheet() {
  const units = Array.from({ length: 30 }, (_, index) => [String(101 + index), "Tipo A", 500_000 + index, "Maria Compradora"] as (string | number | null)[]);
  const oneWord = "PlantaComNomeSemEspaco".repeat(8);
  units.push(["201", oneWord, "596.000", null], ["202", oneWord, "600.000", null]);
  return {
    name: "tabela.xlsx",
    mimeType: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    buffer: Buffer.from(xlsxOf({ rows: [["Unidade", "Tipo", "Valor", "Comprador"], ...units] })),
  };
}

test("nothing of the steps of the spreadsheet is lost with the text of the browser at 200%, at 320px", async ({ page }) => {
  await largeText(page);
  await serve(page);
  await page.goto(`/imoveis/empreendimentos/${record.id}`);
  await page.getByRole("button", { name: "Importar planilha" }).click();
  const sheet = page.getByRole("dialog", { name: "Importar planilha" });
  const next = sheet.getByRole("button", { name: "Continuar" });
  const step = (name: string) => expect(sheet.getByRole("heading", { name })).toBeFocused();
  await step("Escolha o arquivo");
  await expectNothingLost(page, sheet.getByRole("button", { name: "Escolher arquivo" }));

  await sheet.getByLabel("Planilha").setInputFiles(spreadsheet());
  await step("O que há em cada coluna?");
  // Its table scrolls to the side, inside a region of its own: only what is around it is measured.
  await sheet.getByRole("region", { name: "Primeiras linhas da planilha" }).evaluate((table) => (table.style.display = "none"));
  await next.click();
  await expect(sheet.getByText("Escolha a coluna do preço.")).toBeVisible();
  await expectNothingLost(page, next);
  await sheet.getByLabel("Linha dos títulos").selectOption({ index: 2 });
  await sheet.getByLabel("Planta", { exact: true }).selectOption({ label: "Coluna B: Tipo" });
  await sheet.getByLabel("Preço", { exact: true }).selectOption({ label: "Coluna C: Valor" });
  await next.click();

  await step("Como estão os preços nesta planilha?");
  await next.click();
  await expect(sheet.getByText("Escolha como ler os preços.")).toBeVisible();
  await expectNothingLost(page, next);
  await sheet.getByRole("radio", { name: "596.000 é R$ 596.000,00" }).click();
  await next.click();

  await step("Qual é a planta de cada linha?");
  await sheet.getByLabel("Tipo A").selectOption({ index: 3 });
  await sheet.getByLabel(/^PlantaComNome/).selectOption({ index: 2 });
  await expectNothingLost(page, next);
  await next.click();

  await step("Qual preço vale para a planta?");
  await expectNothingLost(page, next);
  for (const highest of await sheet.getByRole("radio", { name: /^O maior/ }).all()) await highest.click();
  await next.click();

  await step("Confira antes de salvar");
  await expect(sheet.getByText("Preço da planilha, linha 31.")).toBeVisible();
  await expectNothingLost(page, sheet.getByRole("button", { name: "Salvar tabela" }));
  await sheet.getByLabel("Vale a partir de").fill("2027-02-01");
  await sheet.getByRole("button", { name: "Voltar" }).click();
  const question = page.getByRole("alertdialog", { name: "Descartar o que você mudou aqui?" });
  await expect(question).toBeVisible();
  await expectNothingLost(page, question.getByRole("button", { name: "Descartar" }));
});

test("imports the price list from a spreadsheet, unpacked by the browser", async ({ page }) => {
  await serve(page);
  // The document does not grow with what overflows inside the sheet.
  const expectFits = () =>
    expect.poll(() => sheet.evaluate((node) => [...node.children].every((part) => part.scrollWidth <= part.clientWidth))).toBe(true);
  await page.goto(`/imoveis/empreendimentos/${record.id}`);
  const requests: string[] = [];
  await page.getByRole("button", { name: "Importar planilha" }).click();
  const sheet = page.getByRole("dialog", { name: "Importar planilha" });
  page.on("request", (request) => requests.push(`${request.url()} ${request.postData() ?? ""}`));
  await sheet.getByLabel("Planilha").setInputFiles(spreadsheet());
  await expect(sheet.getByRole("heading", { name: "O que há em cada coluna?" })).toBeFocused();
  for (const width of [320, 360, 1280]) {
    await page.setViewportSize({ width, height: 800 });
    await expectAccessible(page, width);
  }
  await sheet.getByLabel("Linha dos títulos").selectOption({ index: 2 });
  await sheet.getByLabel("Planta", { exact: true }).selectOption({ label: "Coluna B: Tipo" });
  await sheet.getByLabel("Preço", { exact: true }).selectOption({ label: "Coluna C: Valor" });
  await sheet.getByRole("button", { name: "Continuar" }).click();
  await page.setViewportSize({ width: 320, height: 800 });
  await expect(sheet.getByRole("heading", { name: "Como estão os preços nesta planilha?" })).toBeFocused();
  await expectAccessible(page, 320);
  await expectFits();
  await sheet.getByRole("radio", { name: "596.000 é R$ 596.000,00" }).click();
  await sheet.getByRole("button", { name: "Continuar" }).click();
  await expect(sheet.getByRole("heading", { name: "Qual é a planta de cada linha?" })).toBeFocused();
  await sheet.getByLabel("Tipo A").selectOption({ index: 3 });
  await sheet.getByLabel(/^PlantaComNome/).selectOption({ index: 2 });
  await expectAccessible(page, 320);
  await expectFits();
  await sheet.getByRole("button", { name: "Continuar" }).click();
  await expect(sheet.getByRole("heading", { name: "Qual preço vale para a planta?" })).toBeFocused();
  await expectAccessible(page, 320);
  await expectFits();
  for (const highest of await sheet.getByRole("radio", { name: /^O maior/ }).all()) await highest.click();
  await sheet.getByRole("button", { name: "Continuar" }).click();
  await expect(sheet.getByRole("heading", { name: "Confira antes de salvar" })).toBeFocused();
  await expect(sheet.getByText("Preço da planilha, linha 31.")).toBeVisible();
  await expectAccessible(page, 320);
  await expectFits();
  const first = sheet.getByLabel("Preço", { exact: true }).first();
  await expect(first).toHaveValue("600.000,00");
  await sheet.getByRole("radio", { name: "596.000 é R$ 596,00" }).click();
  await expect(first).toHaveValue("600,00");
  await expect(sheet.getByLabel("Preço", { exact: true }).last()).toHaveValue("500.029,00");
  expect(requests.join()).not.toContain("Maria");
});

for (const size of middleSizes) {
  test(`the developments, one of them and its forms are in place at ${size.width}x${size.height}`, async ({ page }) => {
    await page.setViewportSize(size);
    await serve(page);
    await page.goto("/imoveis/empreendimentos");
    await expect(page.getByRole("link", { name: longName })).toBeVisible();
    await expectInPlace(page);
    await page.getByRole("button", { name: "Cadastrar empreendimento" }).click();
    await expectInPlace(page, page.getByRole("dialog", { name: "Cadastrar empreendimento" }).getByRole("button", { name: "Salvar" }));
    await page.goto(`/imoveis/empreendimentos/${record.id}`);
    await expect(page.getByText("Empreendimento cadastrado")).toBeVisible();
    await expectInPlace(page);
    await page.getByRole("region", { name: "Plantas e preços" }).getByRole("button", { name: "Nova tabela" }).click();
    const newList = page.getByRole("dialog", { name: "Nova tabela" });
    await expect(newList.getByLabel("Preço").first()).toBeVisible();
    await expectInPlace(page, newList.getByRole("button", { name: "Salvar tabela" }));
  });
}
