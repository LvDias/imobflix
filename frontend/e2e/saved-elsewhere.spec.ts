import type { Locator, Page } from "@playwright/test";
import { savedProfile } from "../features/profile/components/test-support";
import type { components } from "../lib/api/schema";
import { expect, financeBooks, owner, successStatus, test } from "./test";
import { openRecordRows } from "./record-rows";

test.beforeEach(({ context }) => openRecordRows(context));

test.describe.configure({ mode: "parallel" });

// A form was sent, and the person went to another page before the answer. Next keeps the first page, hidden, and the two
// share the address: a success may not touch the page on screen. The sheet that was left closes when the person is back.

type Schemas = components["schemas"];

const uuid = (tail: string) => `0193e0a0-0000-7000-8000-0000000000${tail}`;
const at = "2026-12-01T15:00:00Z";
const category = (tail: string, name: string, group: Schemas["EntryGroupDto"]) => ({ id: uuid(tail), name, group, version: 1 });
const marketing = category("c1", "Marketing", "expense");
const catalog: Schemas["CatalogDto"] = {
  accounts: [],
  cards: [],
  categories: [marketing, category("c2", "Aportes dos sócios", "contribution"), category("c3", "Retiradas dos sócios", "withdrawal")],
  subcategories: [],
  ids_with_entries: [],
};
const entry: Schemas["EntryDto"] = {
  id: uuid("e1"),
  version: 1,
  date: "2026-12-18",
  description: "Placa de venda",
  group: "expense",
  category: { id: marketing.id, name: marketing.name },
  payment_method: "pix",
  amount: 5_000,
  status: "settled",
  frequency: "once",
  origin: "manual",
  is_linked: false,
  has_hidden_side: false,
};
const contact: Schemas["ContactDto"] = {
  id: uuid("b1"),
  version: 3,
  contact_type: "person",
  name: "Bia Teste",
  whatsapp: "+5562999990000",
  profiles: ["buyer"],
  labels: [],
  first_contact_on: "2026-12-01",
  legal_basis: "pre_contract",
};
const property: Schemas["PropertyDto"] = {
  id: uuid("a1"),
  version: 1,
  code: "IMV-0001",
  status: "available",
  title: "Casa inventada",
  title_is_manual: true,
  automatic_title: "Casa, Setor Inventado",
  purpose: "sale",
  category: "house",
  state: "GO",
  city: "Goiânia",
  district: "Setor Inventado",
  total_area_unit: "square_meter",
  guarantees: [],
  reference_points: [],
  missing: [],
  can_manage: true,
  has_price_history: false,
  created_at: at,
  updated_at: at,
};
const none = { income: 0, expense: 0, investment: 0, redemption: 0, contribution: 0, withdrawal: 0 };
const permissions = [...(owner.workspace?.permissions ?? []), "property:read", "property:write", "property:manage"];
const failure = (status: number, code: string) => ({ status, json: { error: { code, field: null, message: "x" } } });

function answerOf(path: string) {
  if (path === "me") return { data: { ...owner, properties_enabled: true, can_register_properties: true, workspace: { ...owner.workspace, permissions } } };
  // The record of a property reads the CRECI in it, to send the property to a customer.
  if (path === "profile") return { data: savedProfile };
  if (path === "finance/books") return { data: financeBooks };
  if (/^finance\/books\/\w+\/catalog$/.test(path)) return { data: catalog };
  if (/^finance\/books\/\w+\/entries$/.test(path)) return { data: [entry], meta: { page: 1, per_page: 20, total: 1 }, totals: none };
  if (path === `contacts/${contact.id}`) return { data: contact };
  if (path === "contacts") return { data: [contact], meta: { page: 1, per_page: 20, total: 1 } };
  if (path === `properties/${property.id}`) return { data: property };
  if (path.endsWith("/arrival")) return { data: null };
  if (path === `properties/${property.id}/owners`) return { data: { property_version: 1, owners: [] } };
  if (path === `properties/${property.id}/registry-number`) return { data: { property_version: 1, masked: null } };
  return { data: [], meta: { page: 1, per_page: 20, total: 0 }, totals: none, books: [] };
}

type Reply = { status?: number; json?: unknown };

// Every request that changes something waits for `answer`.
async function serve(page: Page) {
  const answer = Promise.withResolvers<Reply>();
  const sent: string[] = [];
  const removed: string[] = [];
  await page.route("**/api/**", async (route) => {
    const request = route.request();
    const path = new URL(request.url()).pathname.replace("/api/", "");
    if (path === "assistant") return route.fulfill(failure(404, "not_found"));
    if (path === "finance/books" && request.method() === "GET") {
      const data = financeBooks.filter(({ id }) => !removed.includes(id));
      return route.fulfill({ json: { data } });
    }
    if (request.method() === "GET" || path === "contacts/matches") return route.fulfill({ json: answerOf(path) });
    sent.push(path);
    return route.fulfill({ status: successStatus(request), ...(await answer.promise) });
  });
  return { sent, answer, removed };
}

const go = (page: Page, url: string) =>
  page.evaluate((url) => {
    (window as unknown as { next: { router: { push: (url: string) => void } } }).next.router.push(url);
  }, url);
const sheet = (page: Page, name: string) => page.getByRole("dialog", { name, exact: true }).filter({ visible: true });
const press = (within: Page | Locator, name: string | RegExp) => within.getByRole("button", { name }).filter({ visible: true }).first().click();

type Case = {
  name: string;
  url: string;
  title: string;
  send: (page: Page) => Promise<void>;
  reply: Reply;
  said: string | RegExp;
};

const december = "livro=empresa&ano=2026&mes=12";
async function fillEntry(page: Page) {
  const form = sheet(page, "Novo lançamento");
  await form.getByLabel("Valor em reais").fill("50,00");
  await form.getByLabel("Descrição").fill("Placa");
  await form.getByLabel("Categoria").selectOption({ label: "Marketing" });
  return form;
}
const saved = { json: { data: [entry] } };
const newEntry = { url: `/financeiro/lancamentos?${december}&novo=1`, title: "Novo lançamento", reply: saved, said: "Lançamento salvo." };

const cases: Case[] = [
  { ...newEntry, name: "a new entry", send: async (page) => press(await fillEntry(page), "Salvar") },
  { ...newEntry, name: "an entry, and then another", send: async (page) => press(await fillEntry(page), "Salvar e lançar outro") },
  {
    name: "the removal of an entry",
    url: `/financeiro/lancamentos?${december}`,
    title: "Editar lançamento",
    send: async (page) => {
      await press(page, /Placa de venda/);
      await press(sheet(page, "Editar lançamento"), "Excluir");
      await page.getByRole("alertdialog").getByRole("button", { name: "Excluir" }).click();
    },
    reply: { json: { data: [entry] } },
    said: /excluído/,
  },
  {
    name: "a new book",
    url: "/financeiro/ajustes?secao=livros&novo=1",
    title: "Criar livro",
    send: async (page) => {
      const form = sheet(page, "Criar livro");
      await form.getByRole("radio", { name: "Empresa (PJ)" }).check();
      await press(form, "Criar livro");
    },
    reply: { json: { data: { ...financeBooks[0], id: "novo" } } },
    said: "Livro criado.",
  },
  {
    name: "a new property",
    url: "/imoveis?novo=1",
    title: "Cadastrar imóvel",
    send: async (page) => {
      const form = sheet(page, "Cadastrar imóvel");
      await form.getByRole("radio", { name: "Venda", exact: true }).click();
      await form.getByRole("radio", { name: "Casa", exact: true }).click();
      await press(form, "Continuar");
      await form.getByLabel("Estado (UF)").fill("GO");
      await form.getByLabel("Cidade").fill("Goiânia");
      await form.getByLabel("Bairro").fill("Setor Inventado");
      await press(form, "Salvar");
    },
    reply: { json: { data: property } },
    said: "Imóvel cadastrado: IMV-0001.",
  },
  {
    name: "a deal created from a property",
    url: `/imoveis/${property.id}`,
    title: "Novo negócio",
    send: async (page) => {
      await press(page, "Criar negócio");
      const form = sheet(page, "Novo negócio");
      await form.getByRole("searchbox").fill("bia");
      await press(form, /^Bia Teste/);
      await form.getByRole("radio", { name: "Comprar" }).click();
      await press(form, /^Criar|^Salvar/);
    },
    reply: { json: { data: { id: uuid("d1"), version: 1 } } },
    said: "Negócio criado.",
  },
];

for (const { name, url, title, send, reply, said } of cases) {
  test(`${name}: the new customer being typed on another page stays, and the sheet that was left closes on the way back`, async ({ page }) => {
    const { sent, answer } = await serve(page);
    await page.goto(url);
    await send(page);
    await expect.poll(() => sent.length).toBe(1);
    await go(page, "/clientes?novo=1");
    const other = sheet(page, "Novo cliente");
    await other.getByLabel("Nome").fill("Leo Inventado");
    answer.resolve(reply);
    await expect(page.getByText(said)).toHaveCount(1);
    await page.waitForTimeout(500);
    await expect(page).toHaveURL(/\/clientes\?novo=1$/);
    await expect(other.getByLabel("Nome")).toHaveValue("Leo Inventado");
    await page.goBack();
    await expect(page).toHaveURL((now) => now.pathname === new URL(url, "http://x").pathname);
    await expect(sheet(page, title)).toHaveCount(0);
    await page.waitForTimeout(300);
    await expect(page).toHaveURL((now) => now.pathname === new URL(url, "http://x").pathname && !now.searchParams.has("novo"));
    expect(sent).toHaveLength(1);
  });
}

test("a new customer: the deal being typed on another page stays, and the sheet that was left closes on the way back", async ({ page }) => {
  const { sent, answer } = await serve(page);
  await page.goto("/clientes?novo=1");
  await sheet(page, "Novo cliente").getByLabel("Nome").fill("Leo Inventado");
  await sheet(page, "Novo cliente").getByLabel("WhatsApp").fill("62999990001");
  await press(sheet(page, "Novo cliente"), "Salvar");
  await expect.poll(() => sent.length).toBe(1);
  await go(page, "/negocios?novo=1");
  const value = sheet(page, "Novo negócio").getByLabel("Valor em reais (opcional)");
  await value.fill("650.000,00");
  answer.resolve({ json: { data: { ...contact, id: uuid("b2") } } });
  await expect(page.getByText("Cliente cadastrado.")).toHaveCount(1);
  await page.waitForTimeout(500);
  await expect(page).toHaveURL(/\/negocios\?novo=1$/);
  await expect(value).toHaveValue("650.000,00");
  await page.goBack();
  await expect(page).toHaveURL(/\/clientes$/);
  await expect(sheet(page, "Novo cliente")).toHaveCount(0);
});

test("a customer that was removed does not take the person away from another page", async ({ page }) => {
  const { sent, answer } = await serve(page);
  await page.goto(`/clientes/${contact.id}`);
  await press(page, "Remover cliente");
  await page.getByRole("alertdialog").getByRole("button", { name: /^Remover/ }).click();
  await expect.poll(() => sent.length).toBe(1);
  await go(page, "/negocios?novo=1");
  const value = sheet(page, "Novo negócio").getByLabel("Valor em reais (opcional)");
  await value.fill("650.000,00");
  answer.resolve({ json: { data: contact } });
  await expect(page.getByText("Cliente removido.")).toHaveCount(1);
  await page.waitForTimeout(500);
  await expect(page).toHaveURL(/\/negocios\?novo=1$/);
  await expect(value).toHaveValue("650.000,00");
});

for (const [what, reply, text] of [
  ["was removed", { status: 204 }, "Imóvel removido."],
  ["is not found", failure(404, "not_found"), "Não encontramos este imóvel. Ele pode já ter sido removido ou ter saído da sua lista."],
] as const) {
  test(`a property that ${what} does not take the person away from another page`, async ({ page }) => {
    const { sent, answer } = await serve(page);
    await page.goto(`/imoveis/${property.id}`);
    await press(page, "Remover imóvel");
    await page.getByRole("alertdialog").getByRole("button", { name: /^Remover/ }).click();
    await expect.poll(() => sent.length).toBe(1);
    await go(page, "/negocios?novo=1");
    const value = sheet(page, "Novo negócio").getByLabel("Valor em reais (opcional)");
    await value.fill("650.000,00");
    answer.resolve(reply);
    await expect(page.getByText(text)).toHaveCount(1);
    await page.waitForTimeout(500);
    await expect(page).toHaveURL(/\/negocios\?novo=1$/);
    await expect(value).toHaveValue("650.000,00");
  });
}

// The answer of a server failure says nothing about the entry: it may have been saved. A refusal says that it was not.
const mayBeSaved = "O envio de “Novo lançamento” pode ter sido salvo. Confira antes de repetir.";

for (const [what, reply, text] of [
  ["was saved", saved, "Lançamento salvo."],
  ["was refused", failure(409, "conflict"), "O envio de “Novo lançamento” falhou."],
  ["may have been saved", failure(500, "internal"), mayBeSaved],
] as const) {
  test(`the transfer opened while the entry is sent stays, and the entry ${what}`, async ({ page }) => {
    const { sent, answer } = await serve(page);
    await page.goto(newEntry.url);
    const form = sheet(page, "Novo lançamento");
    await form.getByRole("radio", { name: "Aporte", exact: true }).click();
    await form.getByLabel("Valor em reais").fill("50,00");
    await form.getByLabel("Descrição").fill("Aporte do mês");
    await form.getByLabel("Categoria").selectOption({ label: "Aportes dos sócios" });
    await press(form, "Salvar");
    await expect.poll(() => sent.length).toBe(1);
    await press(form, "Registre como transferência");
    const transfer = sheet(page, "Transferência entre livros");
    await transfer.getByLabel("Valor em reais").fill("70,00");
    answer.resolve(reply);
    // The person never left the page.
    await expect(page.getByText(text, { exact: true })).toHaveCount(1);
    await page.waitForTimeout(500);
    await expect(page.locator("[data-sonner-toast]")).toHaveCount(1);
    await expect(page.getByText(/falhou/)).toHaveCount(what === "was refused" ? 1 : 0);
    await expect(transfer.getByLabel("Valor em reais")).toHaveValue("70,00");
    if (what !== "may have been saved") return;
    // It stays until "Fechar", and may not hide the buttons of the open sheet, which stand at the bottom of the screen.
    const [notice, footer] = [page.locator("[data-sonner-toast]"), transfer.locator("[data-slot=form-sheet-footer]")];
    for (const viewport of [{ width: 1280, height: 600 }, { width: 360, height: 640 }]) {
      await page.setViewportSize(viewport);
      const bottomOf = async (part: Locator) => {
        const box = (await part.boundingBox())!;
        return box.y + box.height;
      };
      await expect.poll(() => bottomOf(footer)).toBeGreaterThan(viewport.height - 24);
      await expect(notice.getByRole("button", { name: "Fechar" })).toBeInViewport({ ratio: 1 });
      await expect.poll(async () => (await footer.boundingBox())!.y - (await bottomOf(notice))).toBeGreaterThanOrEqual(0);
    }
  });
}

for (const [what, reply, texts, onReturn] of [
  ["failure", failure(500, "internal"), [mayBeSaved], "Não deu para confirmar se foi salvo. Confira antes de repetir."],
  [
    "conflict",
    failure(409, "conflict"),
    [
      "Sua alteração não foi salva, porque estes dados mudaram em outro lugar.",
      "O envio de “Novo lançamento” falhou depois que você saiu da página.",
    ],
    "Estes dados foram alterados em outro lugar.",
  ],
] as const) {
  test(`a ${what} of the finance area tells which form it was, and nothing about a list that is not on screen`, async ({ page }) => {
    const { sent, answer } = await serve(page);
    await page.goto(newEntry.url);
    await press(await fillEntry(page), "Salvar");
    await expect.poll(() => sent.length).toBe(1);
    await go(page, "/configuracoes/perfil");
    await expect(page).toHaveURL(/perfil$/);
    answer.resolve(reply);
    const notice = page.locator("[data-sonner-toast]");
    await expect(notice).toHaveCount(1);
    for (const text of texts) await expect(notice).toContainText(text);
    if (what === "failure") await expect(notice).not.toContainText("falhou");
    await expect(notice).not.toContainText("A lista já mostra");
    await page.goBack();
    const inForm = sheet(page, "Novo lançamento").locator("[data-slot=save-failure]");
    await expect(inForm).toBeFocused();
    await expect(inForm).toContainText(onReturn);
    expect(sent).toHaveLength(1);
  });
}

const discard = async (page: Page, form: Locator) => {
  await press(form, "Cancelar");
  await page.getByRole("button", { name: "Descartar", exact: true }).click();
  await expect(form).toHaveCount(0);
};
const fillCustomer = async (page: Page, name: string) => {
  const form = sheet(page, "Novo cliente");
  await form.getByLabel("Nome").fill(name);
  await form.getByLabel("WhatsApp").fill("62999990001");
  return form;
};
const fillDeal = async (page: Page) => {
  const form = sheet(page, "Novo negócio");
  await form.getByRole("searchbox").fill("bia");
  await press(form, /^Bia Teste/);
  await form.getByRole("radio", { name: "Comprar" }).click();
  await form.getByLabel("Valor em reais (opcional)").fill("100.000,00");
  return form;
};
const fillProperty = async (page: Page) => {
  const form = sheet(page, "Cadastrar imóvel");
  await form.getByRole("radio", { name: "Venda", exact: true }).click();
  await form.getByRole("radio", { name: "Casa", exact: true }).click();
  await press(form, "Continuar");
  await form.getByLabel("Estado (UF)").fill("GO");
  await form.getByLabel("Cidade").fill("Goiânia");
  await form.getByLabel("Bairro").fill("Setor Inventado");
  // To the last step, where the button of the form is the one that saves.
  await press(form, "Continuar");
  await press(form, "Continuar");
  await expect(form.getByRole("heading", { name: "Medidas e cômodos (opcional)" })).toBeFocused();
  return form;
};
const dealSaved = { json: { data: { id: uuid("d1"), version: 1 } } };
const value = "Valor em reais (opcional)";

const creations = [
  { name: "a new customer", url: "/clientes", isInAddress: true, open: "Novo cliente", fill: (page: Page) => fillCustomer(page, "Leo Inventado"), field: "Nome", text: "Rui Inventado", reply: { json: { data: contact } }, said: "Cliente cadastrado." },
  { name: "a new deal", url: "/negocios", isInAddress: true, open: "Novo negócio", fill: fillDeal, field: value, text: "650.000,00", reply: dealSaved, said: "Negócio criado." },
  { name: "a new property", url: "/imoveis", isInAddress: true, open: "Cadastrar imóvel", fill: fillProperty, field: "Categoria", text: "Casa", reply: { json: { data: property } }, said: "Imóvel cadastrado: IMV-0001." },
  { name: "a deal created from a property", url: `/imoveis/${property.id}`, isInAddress: false, open: "Criar negócio", fill: fillDeal, field: value, text: "650.000,00", reply: dealSaved, said: "Negócio criado." },
  { name: "a new entry", url: `/financeiro/lancamentos?${december}`, isInAddress: true, open: "Novo lançamento", fill: fillEntry, field: "Descrição", text: "Outra placa", reply: saved, said: "Lançamento salvo." },
];

for (const { name, url, isInAddress, open, fill, field, text, reply, said } of creations) {
  test(`${name}: discarded while it is sent, and the one opened next stays with its text`, async ({ page }) => {
    const { sent, answer } = await serve(page);
    await page.goto(url);
    await press(page, open);
    const form = await fill(page);
    await form.locator("button[type=submit]").click();
    await expect.poll(() => sent.length).toBe(1);
    await discard(page, form);
    await press(page, open);
    const block = form.getByRole("radio", { name: text, exact: true });
    if (field === "Categoria") await block.click();
    else await form.getByLabel(field).fill(text);
    answer.resolve(reply);
    await expect(page.getByText(said)).toHaveCount(1);
    await page.waitForTimeout(500);
    await expect(page).toHaveURL((now) => now.pathname === url.split("?")[0]);
    if (field === "Categoria") await expect(block).toBeChecked();
    else await expect(form.getByLabel(field)).toHaveValue(text);
  });

  if (!isInAddress) continue;
  test(`${name}: after it was saved with the page left behind, a link that asks for the sheet opens an empty one`, async ({ page }) => {
    const { sent, answer } = await serve(page);
    const asking = `${url}${url.includes("?") ? "&" : "?"}novo=1`;
    await page.goto(asking);
    const form = await fill(page);
    await form.locator("button[type=submit]").click();
    await expect.poll(() => sent.length).toBe(1);
    await go(page, "/configuracoes/perfil");
    await expect(page).toHaveURL(/perfil/);
    answer.resolve(reply);
    await expect(page.getByText(said)).toHaveCount(1);
    await go(page, asking);
    await expect(page).toHaveURL(/novo=1/);
    await page.waitForTimeout(500);
    await expect(form).toHaveCount(1);
    if (field === "Categoria") {
      await expect(form.getByRole("radiogroup", { name: field })).toBeVisible();
      await expect(form.getByRole("radio", { checked: true })).toHaveCount(0);
    } else if (field !== value) await expect(form.getByLabel(field)).toHaveValue("");
    if (field === value) await expect(form.getByRole("button", { name: /Bia Teste/ })).toHaveCount(0);
    await expect(form.locator("button[type=submit]")).toBeEnabled();
    expect(sent).toHaveLength(1);
  });
}

async function removeFirstBook(page: Page) {
  await press(page, "Gerenciar Empresa");
  await press(page, "Excluir livro");
  await page.getByRole("alertdialog").getByRole("button", { name: "Excluir livro" }).click();
}

test("a book that was removed: the address of another page keeps its own book, and what is typed there stays", async ({ page }) => {
  const { sent, answer, removed } = await serve(page);
  await page.goto("/financeiro/ajustes?secao=livros&livro=empresa");
  await removeFirstBook(page);
  await expect.poll(() => sent.length).toBe(1);
  await go(page, "/financeiro/lancamentos?livro=pessoal&novo=1");
  const text = sheet(page, "Novo lançamento").getByLabel("Descrição");
  await text.fill("Mercado");
  removed.push("empresa");
  answer.resolve({ json: { data: null } });
  await expect(page.getByText("Livro excluído.")).toHaveCount(1);
  await page.waitForTimeout(500);
  await expect(page).toHaveURL((now) => now.searchParams.get("livro") === "pessoal" && now.searchParams.get("novo") === "1");
  await expect(text).toHaveValue("Mercado");
  await page.goBack();
  await expect(page).toHaveURL((now) => now.pathname === "/financeiro/ajustes" && now.searchParams.get("livro") !== "empresa");
  await expect(page.getByRole("dialog").filter({ visible: true })).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Gerenciar Pessoal" })).toBeVisible();
  await expect(page.getByText("Livro não encontrado").filter({ visible: true })).toHaveCount(0);
});

for (const isSlow of [false, true]) {
  test(`the first book, removed with the page in sight, does not come back to the address${isSlow ? " of a page opened before the list is read again" : ""}`, async ({ page }) => {
    const { sent, answer, removed } = await serve(page);
    await page.goto("/financeiro/ajustes?secao=livros&livro=empresa");
    await removeFirstBook(page);
    await expect.poll(() => sent.length).toBe(1);
    const reading = Promise.withResolvers<void>();
    if (isSlow) {
      await page.route("**/api/finance/books", async (route) => {
        await reading.promise;
        return route.fallback();
      });
    }
    removed.push("empresa");
    answer.resolve({ json: { data: null } });
    if (!isSlow) await expect(page).toHaveURL((now) => !now.searchParams.has("livro"));
    else await expect(page.getByRole("button", { name: "Gerenciar Pessoal" })).toHaveCount(1);
    await go(page, "/financeiro/lancamentos");
    await expect(page).toHaveURL(/lancamentos/);
    await page.waitForTimeout(500);
    reading.resolve();
    await expect(page).toHaveURL((now) => now.searchParams.get("livro") === "pessoal");
    await expect(page.getByText("Livro excluído.")).toHaveCount(1);
    await expect(page.getByText("Livro não encontrado").filter({ visible: true })).toHaveCount(0);
  });
}

test("a book created in another tab stays in the address while the list is read again", async ({ page }) => {
  await serve(page);
  let books = financeBooks;
  await page.route("**/api/finance/books", (route) => route.fulfill({ json: { data: books } }));
  await page.goto("/financeiro/ajustes?secao=livros");
  await expect(page.getByRole("button", { name: "Gerenciar Pessoal" })).toBeVisible();
  const reading = Promise.withResolvers<void>();
  books = [...financeBooks, { ...financeBooks[0], id: "novo", name: "Livro da outra aba" }];
  await page.route("**/api/finance/books", async (route) => {
    await reading.promise;
    return route.fallback();
  });
  await go(page, "/configuracoes/perfil");
  // Perfil writes its step in the address as soon as it opens, and that drops a navigation asked for just before.
  await expect(page).toHaveURL(/perfil\?etapa=/);
  await go(page, "/financeiro/ajustes?secao=livros&livro=novo");
  await expect(page.getByRole("button", { name: "Gerenciar Pessoal" }).filter({ visible: true })).toHaveCount(1);
  await page.waitForTimeout(500);
  reading.resolve();
  await expect(page.getByRole("button", { name: "Gerenciar Livro da outra aba" })).toBeVisible();
  await expect(page).toHaveURL(/livro=novo$/);
});

test("a customer that may not have been removed is said on another page, and on the record on the way back", async ({ page }) => {
  const { sent, answer } = await serve(page);
  await page.goto(`/clientes/${contact.id}`);
  await press(page, "Remover cliente");
  await page.getByRole("alertdialog").getByRole("button", { name: /^Remover/ }).click();
  await expect.poll(() => sent.length).toBe(1);
  await go(page, "/clientes");
  await expect(page).toHaveURL(/\/clientes$/);
  answer.resolve(failure(500, "internal"));
  const doubt = "Não deu para confirmar se o cliente foi removido. Confira o cliente antes de repetir.";
  await expect(page.locator("[data-sonner-toast]")).toContainText([doubt]);
  await page.goBack();
  await expect(page.getByRole("main").getByRole("alert").filter({ visible: true })).toContainText(doubt);
});
