import { randomUUID } from "node:crypto";
import type { BrowserContext, Locator } from "@playwright/test";
import { businessDate } from "../components/shared/business-date";
import { openAll } from "../e2e/record-rows";
import { createBook, dialog } from "./finance";
import { call, expect, get, heading, newPhone, region, send, signUpOwner, test, type Schemas } from "./test";

type Detail = Schemas["PropertyRentalMonthDetailDto"];

test.describe.configure({ timeout: 180_000 });

/** The first day of a month, so many away from this one. */
function firstOf(months: number) {
  const [year, month] = businessDate().split("-").map(Number);
  return new Date(Date.UTC(year, month - 1 + months, 1)).toISOString().slice(0, 10);
}
const monthOf = (months: number) => firstOf(months).slice(0, 7);
// "Janeiro de 2027", as the screen says it.
const monthName = (months: number) =>
  new Intl.DateTimeFormat("pt-BR", { month: "long", year: "numeric", timeZone: "UTC" })
    .format(new Date(firstOf(months)))
    .replace(/^./, (first) => first.toUpperCase());

/** A rental of R$ 2.500,00 that Ana manages for 10%, receiving the rent herself unless `changes` says otherwise. */
async function registerRental(context: BrowserContext, changes: Partial<Schemas["PropertyRentalTerms"]> = {}) {
  const [owner, tenant] = [
    await send<Schemas["ContactDto"]>(context, "POST", "/contacts", { name: "Olga Inventada", whatsapp: newPhone() }),
    await send<Schemas["ContactDto"]>(context, "POST", "/contacts", { name: "Tomás Inventado", whatsapp: newPhone() }),
  ];
  const { id, code, version } = await send<Schemas["PropertyDto"]>(context, "POST", "/properties", {
    action_id: randomUUID(), purpose: "rent", category: "house", state: "GO", city: "Goiânia", district: "Centro", rent_cents: 250_000,
  });
  await send(context, "PUT", `/properties/${id}/owners`, { version, contact_ids: [owner.id] });
  const { version: property_version } = await get<Schemas["PropertyDto"]>(context, `/properties/${id}`);
  const terms = {
    kind: "residential", starts_on: firstOf(-3), has_no_end: true, landlord_ids: [owner.id], tenant_ids: [tenant.id],
    rent_cents: 250_000, due_day: 10,
    management: { rent_receiver: "broker", fee_percentage: "10", fee_base: "rent", transfer_day: 15 },
    ...changes,
  } satisfies Schemas["PropertyRentalTerms"];
  await send(context, "POST", `/properties/${id}/rentals?action_id=${randomUUID()}`, { property_version, terms });
  const [rental] = await get<Schemas["PropertyRentalDto"][]>(context, `/properties/${id}/rentals`);
  return { code, owner, propertyId: id, path: `/properties/${id}/rentals/${rental.id}`, rentalId: rental.id };
}

test("the control is turned on, and a month is received in parts, transferred, returned, corrected and dismissed", async ({
  page,
  context,
}) => {
  await signUpOwner(context, "Ana");
  const { owner, path, propertyId } = await registerRental(context);
  const section = region(page, "Locação");
  // Due on the 10th of the month before this one: late on any day of today.
  const name = monthName(-1);
  const row = section.getByRole("button", { name: new RegExp(`^${name}`) });
  const month = region(page, name);
  const detail = () => get<Detail>(context, `${path}/months/${monthOf(-1)}`);
  const question = page.getByRole("alertdialog");

  /** Opens a sheet of the month, fills what is given and saves it. */
  async function save(opener: RegExp, title: string, submit: string, fill?: (sheet: Locator) => Promise<unknown>) {
    await month.getByRole("button", { name: opener }).click();
    const sheet = page.getByRole("dialog", { name: title });
    await fill?.(sheet);
    await sheet.getByRole("button", { name: submit }).click();
    return sheet;
  }
  const receive = (amount: string) =>
    save(/^Registrar recebimento/, "Registrar recebimento", "Salvar recebimento", (sheet) =>
      sheet.getByLabel("Valor", { exact: true }).fill(amount),
    );

  await page.goto(`/imoveis/${propertyId}`);
  await openAll(page);

  await test.step("turns the control on from last month", async () => {
    await section.getByRole("button", { name: "Controlar o mês a mês" }).click();
    const sheet = page.getByRole("dialog", { name: "Controlar o mês a mês" });
    const [year, number] = monthOf(-1).split("-");
    await sheet.getByLabel("Mês", { exact: true }).selectOption(number);
    await sheet.getByLabel("Ano", { exact: true }).selectOption(year);
    await sheet.getByRole("radio", { name: /^De fevereiro/ }).click();
    await sheet.getByRole("button", { name: "Começar controle" }).click();
    await expect(page.getByText("Controle mês a mês ligado.").first()).toBeVisible();
    await expect(sheet).toBeHidden();
    // The next month is already there.
    for (const months of [1, 0, -1]) {
      await expect(section.getByRole("button", { name: new RegExp(`^${monthName(months)}`) })).toBeVisible();
    }
    await expect(row).toContainText("Em atraso");
  });

  await test.step("receives the rent in two parts", async () => {
    await row.click();
    await expect(await receive("1.500,00")).toBeHidden();
    await expect(row).toContainText("Faltam R$ 1.000,00");
    expect(await detail()).toMatchObject({ version: 1, received_cents: 150_000, missing_cents: 100_000, earned_fee_cents: 15_000 });
    await expect(await receive("1.000,00")).toBeHidden();
    await expect(row).toContainText("Pago");
    await expect(row).toContainText("A repassar: R$ 2.250,00");
  });

  await test.step("transfers it to the owner", async () => {
    const sheet = await save(/^Registrar repasse/, "Registrar repasse", "Salvar repasse", async (form) => {
      await expect(form.getByRole("radio", { name: owner.name })).toBeChecked();
      await expect(form.getByLabel("Valor", { exact: true })).toHaveValue("2.250,00");
    });
    await expect(sheet).toBeHidden();
    // The fee goes to its review in Financeiro, so nothing asks to enter it by hand.
    await expect(page.locator("[data-content]").filter({ hasText: "Repasse registrado." })).toHaveText("Repasse registrado.");
    await expect(row).not.toContainText("A repassar");
    await expect(month.getByText(new RegExp(`^Repassado para ${owner.name} · R\\$ 2\\.250,00`))).toBeVisible();
    expect(await detail()).toMatchObject({ transferred_cents: 225_000, to_transfer_cents: 0 });
  });

  await test.step("lowers the month below what was paid, and returns the difference", async () => {
    const amounts = await save(/^Mudar valores do mês/, "Mudar valores do mês", "Salvar valores", (sheet) =>
      sheet.getByLabel("Aluguel deste mês").fill("2.400,00"),
    );
    const tick = amounts.getByRole("checkbox", { name: "Confirmo o novo valor" });
    await expect(tick).toBeFocused();
    await tick.click();
    await amounts.getByRole("button", { name: "Salvar valores" }).click();
    await expect(amounts).toBeHidden();
    await expect(row).toContainText("Pago a mais: R$ 100,00");
    const sheet = await save(/^Registrar devolução/, "Registrar devolução ao inquilino", "Salvar devolução");
    await expect(sheet).toBeHidden();
    await expect(row).not.toContainText("Pago a mais");
    expect(await detail()).toMatchObject({ total_cents: 240_000, received_cents: 250_000, returned_cents: 10_000, excess_cents: 0 });
  });

  await test.step("removes a receipt only after what was returned of it", async () => {
    const remove = month.getByRole("button", { name: /^Remover este recebimento, R\$ 1\.000,00/ });
    await remove.click();
    await question.getByRole("button", { name: "Remover", exact: true }).click();
    await expect(question.getByText("Parte deste valor já foi devolvida ao inquilino. Remova a devolução antes.")).toBeVisible();
    await expect(question.getByRole("button")).toHaveText(["Fechar"]);
    await question.getByRole("button", { name: "Fechar" }).click();

    await month.getByRole("button", { name: /^Remover esta devolução/ }).click();
    await question.getByRole("button", { name: "Remover", exact: true }).click();
    await expect(row).toContainText("Pago a mais: R$ 100,00");
    await expect(question).toBeHidden();
    await remove.click();
    await question.getByRole("button", { name: "Remover", exact: true }).click();
    await expect(row).toContainText("Faltam R$ 900,00");
    await expect(month.getByText("Removido", { exact: true })).toHaveCount(2);
    expect(await detail()).toMatchObject({ received_cents: 150_000, returned_cents: 0, missing_cents: 90_000 });
  });

  await test.step("does not delete a rental with a payment", async () => {
    await section.getByRole("button", { name: /^Mais ações da locação/ }).click();
    await section.getByRole("button", { name: /^Excluir registro/ }).click();
    await question.getByRole("button", { name: "Excluir registro" }).click();
    await expect(question.getByText("Esta locação tem pagamentos registrados. Remova os registros antes.")).toBeVisible();
    await question.getByRole("button", { name: "Fechar" }).click();
  });

  await test.step("dismisses this month, and it is owed again", async () => {
    const now = section.getByRole("button", { name: new RegExp(`^${monthName(0)}`) });
    const open = region(page, monthName(0));
    await now.click();
    await open.getByRole("button", { name: /^Mais ações/ }).click();
    await open.getByRole("button", { name: /^Dispensar o mês/ }).click();
    await question.getByRole("button", { name: "Dispensar", exact: true }).click();
    await expect(now).toContainText("Dispensado");
    await expect(open.getByRole("button", { name: /^Registrar/ })).toHaveCount(0);
    expect(await get<Detail>(context, `${path}/months/${monthOf(0)}`)).toMatchObject({ situation: "dismissed", missing_cents: 0 });
    await open.getByRole("button", { name: /^Desfazer dispensa/ }).click();
    await expect(now).not.toContainText("Dispensado");
    expect(await get<Detail>(context, `${path}/months/${monthOf(0)}`)).toMatchObject({ missing_cents: 250_000 });
  });

  await test.step("shows the same after opening the page again", async () => {
    await page.reload();
    await openAll(page);
    await expect(row).toContainText("Faltam R$ 900,00");
  });
});

test("another account sees nothing of the months, and changes nothing", async ({ context, newContext }) => {
  await signUpOwner(context, "Ana");
  const { owner, path, propertyId, rentalId } = await registerRental(context);
  const month = monthOf(-1);
  const control = { rental_version: 1, first_month: month, charged_month: "current" } satisfies Schemas["SetPropertyRentalMonthControlBody"];
  await send(context, "PUT", `${path}/month-control`, control);
  const { rental_version } = await get<Detail>(context, `${path}/months/${month}`);
  const about = { action_id: randomUUID(), rental_version };
  const record = (contents: Schemas["PropertyRentalMonthRecordBody"], month_version: number) => ({
    ...about, action_id: randomUUID(), month_version, record: contents,
  });
  const receipt = { kind: "receipt", on: businessDate(), amount_cents: 100_000 } as const;
  await send(context, "POST", `${path}/months/${month}/records`, record(receipt, 0));
  const [{ id: recordId }] = await get<Schemas["PropertyRentalMonthChangeDto"][]>(context, `${path}/months/${month}/changes`);
  const read = async () => [
    await get(context, `${path}/month-control`),
    await get(context, `${path}/months`),
    await get(context, `${path}/months/${month}`),
    await get(context, `${path}/months/${month}/changes`),
  ];
  const before = await read();

  const other = await newContext();
  await signUpOwner(other, "Caio");
  const versions = `rental_version=${rental_version}&month_version=1`;
  const amounts = { rent_cents: 1, condominium_fee_cents: null, property_tax_cents: null, fee_cents: 0 };
  const at = `${path}/months/${month}`;
  const requests: [string, string, unknown?][] = [
    ["GET", `${path}/month-control`],
    ["GET", `${path}/months`],
    ["GET", at],
    ["GET", `${at}/changes`],
    ["PUT", `${path}/month-control`, { ...control, rental_version }],
    ["POST", `${at}/records`, record(receipt, 1)],
    ["POST", `${at}/records`, record({ kind: "transfer", on: businessDate(), amount_cents: 1, contact_id: owner.id }, 1)],
    ["DELETE", `${at}/records/${recordId}?${versions}`],
    ["PUT", `${at}/amounts`, { ...about, month_version: 1, ...amounts, confirms_excess: true }],
    ["POST", `${at}/contract-amounts`, { ...about, month_version: 1, ...amounts }],
    ["POST", `${at}/dismissal`, { rental_version, month_version: 1 }],
    ["DELETE", `${at}/dismissal?${versions}`],
  ];
  for (const [method, address, data] of requests) {
    expect((await call(other, method, address, data)).status, `${method} ${address}`).toBe(404);
  }

  const page = await other.newPage();
  await page.goto(`/imoveis/${propertyId}?locacao=${rentalId}&mes=${month}`);
  await expect(heading(page, "Não encontramos este imóvel")).toBeVisible();
  await expect(page.getByText(owner.name)).toHaveCount(0);

  // Neither in what is of the whole account.
  for (const address of ["rental-months?filter=late", "rental-months?filter=to_transfer", "rental-months?filter=fee_to_receive", "rental-months?filter=to_check", `rental-months?due_month=${month}`, "rental-month-notices?kind=late", "rental-month-notices?kind=transfer"]) {
    expect(await get(other, `/properties/${address}`), address).toEqual([]);
  }
  expect(await get(other, `/properties/rental-months/summary?due_month=${month}`)).toMatchObject({
    to_receive_cents: 0, late_cents: 0, to_transfer_cents: null, advanced_cents: 0, excess_cents: 0,
    fee_to_receive_cents: null,
    counts: { all: 0, late: 0, to_transfer: 0, fee_to_receive: 0, to_check: 0 },
  });
  await page.goto("/imoveis/alugueis?mostrar=atraso");
  await expect(page.getByText("Nenhum aluguel em atraso.")).toBeVisible();
  expect(await read()).toEqual(before);
});

test("from the notices of Início, the late rents are received, the brokerage and the fee are taken, and the owner is paid", async ({
  page,
  context,
}) => {
  test.setTimeout(240_000);
  await signUpOwner(context, "Ana");
  const company = await createBook(context, "Empresa", "business");
  const month = monthOf(-1);
  const name = monthName(-1);
  const brokerage_cents = 100_000;
  const mine = await registerRental(context, { brokerage_cents });
  const direct = await registerRental(context, {
    brokerage_cents,
    management: { rent_receiver: "landlord", fee_percentage: "10", fee_base: "rent" },
  });
  for (const { path } of [mine, direct]) {
    await send(context, "PUT", `${path}/month-control`, { rental_version: 1, first_month: month, charged_month: "current" });
    // Late or not by the day of the test: out of the way.
    const { rental_version } = await get<Detail>(context, `${path}/months/${monthOf(0)}`);
    await send(context, "POST", `${path}/months/${monthOf(0)}/dismissal`, { rental_version, month_version: 0 });
  }
  const sums = () => get<Schemas["AccountRentalMonthSummaryDto"]>(context, `/properties/rental-months/summary?due_month=${month}`);
  const detail = ({ path }: typeof mine) => get<Detail>(context, `${path}/months/${month}`);
  const linkOf = (place: Locator, { code }: typeof mine) =>
    place.getByRole("listitem").filter({ hasText: code }).getByRole("link");
  const list = page.getByRole("main");
  const late = region(page, /^Aluguéis em atraso/);
  const toTransfer = region(page, /^Repasses para fazer/);
  const row = region(page, "Locação").getByRole("button", { name: new RegExp(`^${name}`) });
  const open = region(page, name);
  const sum = (label: string) => page.locator("dl > div").filter({ has: page.getByText(label, { exact: true }) });

  async function save(opener: RegExp, title: string, submit: string, fill: (sheet: Locator) => Promise<unknown>) {
    await open.getByRole("button", { name: opener }).click();
    const sheet = page.getByRole("dialog", { name: title });
    await fill(sheet);
    await sheet.getByRole("button", { name: submit }).click();
    await expect(sheet).toBeHidden();
  }
  const amount = (sheet: Locator) => sheet.getByLabel("Valor", { exact: true });

  await test.step("Início says what is late, and leads to all of it", async () => {
    await page.goto("/");
    await expect(heading(page, /^Aluguéis em atraso \(2\)/, 2)).toBeVisible();
    await expect(late.getByText(new RegExp(`· ${name} · venceu em 10/`))).toHaveCount(2);
    await expect(toTransfer).toHaveCount(0);
    await late.getByRole("link", { name: "Ver aluguéis em atraso" }).click();
    await expect(heading(page, "Aluguéis do mês")).toBeVisible();
    await expect(page.getByRole("radio", { name: /^Em atraso \(2\)/ })).toBeChecked();
    // Of the one paid straight to the owner, only the fee is hers.
    await expect(sum("Em atraso")).toContainText("R$ 2.750,00");
    await page.getByRole("button", { name: /^Dinheiro dos proprietários/ }).click();
    await expect(sum("De proprietários com você")).toContainText("R$ 0,00");
  });

  await test.step("the rent comes in, on the day that it came", async () => {
    await linkOf(list, mine).click();
    await expect(row).toBeFocused();
    await save(/^Registrar recebimento/, "Registrar recebimento", "Salvar recebimento", async (sheet) => {
      await expect(amount(sheet)).toHaveValue("2.500,00");
      await sheet.getByLabel("Dia do recebimento").fill(`${month}-10`);
    });
    await expect(row).toContainText("A repassar: R$ 2.250,00");
  });

  await test.step("Início asks for the transfer, and the page of the month has it", async () => {
    await page.goto("/");
    await expect(heading(page, /^Aluguéis em atraso \(1\)/, 2)).toBeVisible();
    await expect(heading(page, /^Repasses para fazer \(1\)/, 2)).toBeVisible();
    await expect(toTransfer.getByText(new RegExp(`· ${name} · desde 15/`))).toBeVisible();
    await toTransfer.getByRole("link", { name: "Ver repasses" }).click();
    await expect(page.getByRole("radio", { name: /^A repassar \(1\)/ })).toBeChecked();
    await page.getByRole("button", { name: /^Dinheiro dos proprietários/ }).click();
    await expect(sum("De proprietários com você")).toContainText("R$ 2.250,00");
    await expect(linkOf(list, direct)).toHaveCount(0);
    await linkOf(list, mine).click();
    await expect(row).toBeFocused();
  });

  await test.step("the brokerage is deducted from the transfer, and the rest is passed on", async () => {
    await save(/^Registrar desconto/, "Registrar desconto do repasse", "Salvar desconto", async (sheet) => {
      await sheet.getByLabel("Motivo do desconto").selectOption({ label: "Comissão da locação" });
      await expect(sheet.getByText("Faltam R$ 1.000,00 da comissão. Neste mês cabem R$ 1.000,00.")).toBeVisible();
      await expect(amount(sheet)).toHaveValue("1.000,00");
    });
    await expect(row).toContainText("A repassar: R$ 1.250,00");
    await save(/^Registrar repasse/, "Registrar repasse", "Salvar repasse", (sheet) =>
      expect(amount(sheet)).toHaveValue("1.250,00"),
    );
    // The fee goes to its review in Financeiro, so nothing asks to enter it by hand.
    await expect(page.locator("[data-content]").filter({ hasText: "Repasse registrado." })).toHaveText("Repasse registrado.");
    await expect(row).not.toContainText("A repassar");
    expect(await detail(mine)).toMatchObject({ deducted_cents: 100_000, transferred_cents: 125_000, to_transfer_cents: 0 });
    expect(await get(context, `${mine.path}/month-control`)).toMatchObject({ brokerage_missing_cents: 0 });
  });

  await test.step("the fee waits in Financeiro, and enters the book once, when it is confirmed", async () => {
    const waiting = async () =>
      (await get<Schemas["RentalFeeDto"][]>(context, "/finance/rental-fees?view=to_review")).map(({ kind, amount }) => `${kind} ${amount}`).sort();
    const entries = () => get<Schemas["EntryDto"][]>(context, `/finance/books/${company.id}/entries?year=${month.slice(0, 4)}`);
    // By the queue of the events. The brokerage was recorded after the fee: with both there, no other is on its way.
    await expect.poll(waiting, { timeout: 30_000 }).toEqual(["administration 25000", "brokerage 100000"]);
    expect(await entries()).toEqual([]);

    await page.goto("/financeiro");
    await page.getByRole("button", { name: "Mais em Financeiro" }).click();
    await dialog(page, "Mais em Financeiro").getByRole("link", { name: /^Taxas de aluguel/ }).click();
    await expect(heading(page, "Taxas de aluguel")).toBeVisible();
    const confirm = page.getByRole("button", { name: new RegExp(`^Confirmar: Taxa de administração, ${mine.code} `) });
    await expect(confirm).toHaveCount(1);
    await confirm.click();
    const form = dialog(page, "Confirmar taxa");
    await expect(form.getByText(/^R\$\s250,00$/)).toBeVisible();
    await expect(form.getByLabel("Data", { exact: true })).toHaveValue(`${month}-10`);
    await form.getByLabel("Categoria", { exact: true }).selectOption(company.category("Outras receitas"));
    await form.getByRole("button", { name: "Confirmar taxa" }).click();
    await expect(page.getByText("Taxa confirmada.")).toBeVisible();
    await expect(confirm).toHaveCount(0);

    const description = `Taxa de administração, ${mine.code}, ${name.toLowerCase()}`;
    expect(await entries()).toMatchObject([
      { amount: 25_000, date: `${month}-10`, description, group: "income", origin: "rental_fee", status: "settled" },
    ]);
    expect(await waiting()).toEqual(["brokerage 100000"]);
    await page.getByLabel("Mostrar", { exact: true }).selectOption({ label: "Confirmadas" });
    await page.getByRole("link", { name: /^Ver lançamentos: Taxa de administração/ }).click();
    await expect(page.getByRole("row").filter({ hasText: description })).toContainText("250,00");
  });

  await test.step("of the rent paid to the owner, the brokerage and the fee are recorded apart", async () => {
    await page.goto(`/imoveis/${direct.propertyId}?locacao=${direct.rentalId}&mes=${month}`);
    await expect(row).toBeFocused();
    await save(/^Registrar pagamento/, "Registrar pagamento ao proprietário", "Salvar pagamento", (sheet) =>
      expect(amount(sheet)).toHaveValue("2.500,00"),
    );
    await expect(row).toContainText("Taxa a receber: R$ 250,00");
    expect(await sums()).toMatchObject({ fee_to_receive_cents: 25_000, counts: { fee_to_receive: 1 } });
    await save(/^Registrar taxa/, "Registrar taxa recebida", "Salvar taxa", async (sheet) => {
      await sheet.getByRole("radio", { name: "Comissão da locação" }).click();
      await expect(amount(sheet)).toHaveValue("1.000,00");
    });
    await expect(open.getByText(/^Taxa recebida: Comissão da locação · R\$ 1\.000,00/)).toBeVisible();
    // The brokerage does not pay the fee of the month.
    await expect(row).toContainText("Taxa a receber: R$ 250,00");
    await save(/^Registrar taxa/, "Registrar taxa recebida", "Salvar taxa", (sheet) =>
      expect(amount(sheet)).toHaveValue("250,00"),
    );
    await expect(row).not.toContainText("Taxa a receber");
    expect(await detail(direct)).toMatchObject({ fee_to_receive_cents: 0, received_fee_cents: 25_000 });
  });

  await test.step("nothing is left to do, and the month keeps both", async () => {
    expect(await sums()).toMatchObject({
      to_receive_cents: 0, late_cents: 0, to_transfer_cents: 0, advanced_cents: 0, excess_cents: 0,
      fee_to_receive_cents: 0,
      counts: { all: 2, late: 0, to_transfer: 0, fee_to_receive: 0, to_check: 0 },
    });
    await page.goto("/imoveis/alugueis");
    await page.getByRole("button", { name: "Mês anterior" }).click();
    await expect(page.getByText(new RegExp(`^Vencem em ${name}$`, "i"))).toBeVisible();
    for (const one of [mine, direct]) await expect(linkOf(list, one)).toContainText("Pago");
    await page.getByRole("radio", { name: /^A repassar/ }).click();
    await expect(page.getByText("Nada para repassar agora.")).toBeVisible();
    const notices = ["late", "transfer"].map((kind) => page.waitForResponse((response) => response.url().includes(`rental-month-notices?kind=${kind}`)));
    await page.goto("/");
    await Promise.all(notices);
    await expect(late).toHaveCount(0);
    await expect(toTransfer).toHaveCount(0);
  });
});
