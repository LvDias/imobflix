import type { Page } from "@playwright/test";
import { handOver, read, register, team, type Failure, type Member } from "./agency";
import {
  ask,
  attach,
  cancel,
  contest,
  erasure,
  erasuresOf,
  noticesOf,
  runRoutines,
  tryToAsk,
  writtenRequest,
} from "./erasure";
import { databaseDump, moveTerm, moveTerms, newCpf, stopRoutines, takeMail, webUrl } from "./stack";
import {
  address,
  auditRecords,
  button,
  call,
  expect,
  get,
  heading,
  newPhone,
  region,
  send,
  shownAccount,
  signUpAgency,
  signUpOwner,
  test,
  type Schemas,
} from "./test";

// One after the other: they share the routine, which lists the requests once and then goes on with that list.
test.describe.configure({ mode: "default", timeout: 300_000 });

const nobody = "00000000-0000-7000-8000-000000000000";
const formatDay = (day: string) => day.split("-").reverse().join("/");
const today = () => new Intl.DateTimeFormat("sv-SE", { timeZone: "America/Sao_Paulo" }).format(new Date());
const unique = () => newPhone().slice(3);

const refusal = ({ status, body }: { status: number; body?: Partial<Failure> }) => [status, body?.error?.code, body?.error?.field ?? null];
const needsRequest = "Este cliente foi trazido por outra pessoa. Para apagar, abra um pedido: ela tem alguns dias para contestar.";
const message = ({ status, body }: { status: number; body?: Partial<Failure> }) => [status, body?.error?.message];

async function upload({ context }: Member, contactId: string, name: string, dealId?: string) {
  const owner = `contact_id=${contactId}${dealId ? `&deal_id=${dealId}` : ""}`;
  const response = await context.request.post(`${webUrl}/api/contact-documents?kind=contract&${owner}`, {
    headers: { Origin: webUrl, ...(await shownAccount(context)), "X-File-Name": name, "Content-Type": "application/octet-stream" },
    data: Buffer.from(`%PDF-1.7 ${name}`),
  });
  expect(response.status(), await response.text()).toBe(201);
  return ((await response.json()) as Schemas["ContactDocumentResponse"]).data.id;
}

/** Signed for the browser and good for two minutes: ask right before the step that may erase the file. */
const addressOf = async ({ context }: Member, path: string) => (await send<{ url: string }>(context, "POST", `${path}/reveals`)).url;
const inStorage = async ({ context }: Member, url: string) => (await context.request.get(url)).status();

/** The kinds of notice about erasing, oldest first. The customer of `runRoutines` is of other people. */
const toldTo = async (member: Member) =>
  (await noticesOf(member))
    .map(({ kind }) => kind)
    .filter((kind) => kind.startsWith("erasure_"))
    .toReversed();

/** What waits for the reader, as Início and the tab of the page of requests count it. */
async function expectWaiting({ context }: Member, total: number) {
  const { body } = await call<Schemas["ErasureListResponse"]>(context, "GET", "/erasure-requests?answerable=true");
  expect(body.meta.total).toBe(total);
  const page = await context.newPage();
  await page.goto("/", { waitUntil: "networkidle" });
  await expect(region(page, `Pedidos para apagar dados (${total})`)).toHaveCount(total ? 1 : 0);
  await page.goto("/clientes/apagamentos", { waitUntil: "networkidle" });
  await expect(page.getByRole("link", { name: total ? `Apagar dados (${total})` : "Apagar dados", exact: true })).toBeVisible();
  await page.close();
}

const notice = (page: Page, item: string) =>
  page.getByRole("note").filter({ has: page.getByRole("heading", { name: `Pedido para apagar ${item}`, exact: true }) });
const wholeCustomer = "todos os dados do cliente";

/** Fills in the sheet that asks, already open, and sends it. */
async function sendAsking(page: Page, { password }: Member, file?: typeof writtenRequest) {
  const sheet = page.getByRole("dialog", { name: "Pedir para apagar dados" });
  await sheet.getByLabel("Motivo").fill("Ela pediu só isto");
  if (file) await sheet.locator("input[type=file]").setInputFiles(file);
  await sheet.getByLabel("Senha atual", { exact: true }).fill(password);
  await sheet.getByRole("button", { name: "Enviar pedido" }).click();
  await expect(page.getByText("Pedido enviado. Nada foi apagado ainda.")).toBeVisible();
  await expect(sheet).toHaveCount(0);
}

/** Removing a file of the broker is refused, and the refusal leads to asking. */
async function askForFile(page: Page, owner: Member, name: string) {
  await page.getByRole("button", { name: `Remover ${name}`, exact: true }).click();
  await page.getByRole("alertdialog").getByRole("button", { name: "Remover", exact: true }).click();
  await page.getByRole("button", { name: "Pedir para apagar um arquivo (Contrato)" }).click();
  await sendAsking(page, owner);
}

test("nobody contests: nothing is erased before the term, and after it the person is gone from every place", async ({
  page,
  context,
  newContext,
}) => {
  const people = await team(context, newContext);
  const { ana, bruno, caio } = people;
  const mark = unique();
  const email = `bia.${mark}@example.com`;
  const bia = await register(bruno, `Bia Inventada ${mark}`, {
    document: { type: "cpf", value: newCpf() },
    rg: "1234567",
    ...address,
    street: `Rua ${mark}`,
    email,
    notes: `Observação ${mark}`,
  });
  const file = await upload(bruno, bia.id, `rg-${mark}.pdf`);
  const reason = `A pessoa ${mark} pediu`;

  const atOnce = await call<Failure>(context, "POST", `/contacts/${bia.id}/anonymize`, { name: bia.name });
  expect(message(atOnce)).toEqual([409, needsRequest]);
  const { contest_until: promised } = await get<{ contest_until: string }>(context, `/contacts/${bia.id}/anonymize`);

  await test.step("the owner asks on the record, with the password, and reads that nothing was erased", async () => {
    await page.goto(`/clientes/${bia.id}`);
    const privacy = region(page, "Dados e privacidade");
    await expect(privacy.getByRole("button", { name: "Exportar dados" })).toBeVisible();
    await expect(privacy.getByRole("button", { name: "Anonimizar" })).toHaveCount(0);
    await privacy.getByRole("button", { name: "Pedir para apagar" }).click();
    const sheet = page.getByRole("dialog", { name: "Pedir para apagar dados" });
    await expect(sheet.getByText(`pode contestar até o fim do dia ${formatDay(promised)}`)).toBeVisible();
    await sheet.getByLabel("Motivo").fill(reason);
    await sheet.getByLabel("Senha atual", { exact: true }).fill("Senha-errada-1!");
    await sheet.getByRole("button", { name: "Enviar pedido" }).click();
    await expect(sheet.getByLabel("Senha atual", { exact: true })).toHaveAttribute("aria-invalid", "true");
    expect(await erasuresOf(ana)).toEqual([]);
    await sheet.getByLabel("Senha atual", { exact: true }).fill(ana.password);
    await sheet.getByRole("button", { name: "Enviar pedido" }).click();
    await expect(page.getByText("Pedido enviado. Nada foi apagado ainda.")).toBeVisible();
    await expect(notice(page, wholeCustomer)).toContainText(`pode contestar até o fim do dia ${formatDay(promised)}`);
  });

  const [{ id }] = await erasuresOf(ana);
  expect(await erasure(ana, id)).toMatchObject({ status: "open", contest_until: promised, broker_id: bruno.id, requested_by_id: ana.id, reason });
  const again = await tryToAsk(ana, bia.id);
  expect(message(again)).toEqual([409, "Já existe um pedido aberto para apagar isto."]);

  await test.step("the broker is told at once, by an e-mail that names no customer", async () => {
    await runRoutines(people);
    const text = await takeMail(bruno.email, "Pedido para apagar dados de um cliente");
    const { workspace } = await get<Schemas["CurrentUserDto"]>(bruno.context, "/me");
    expect(text).toContain(`/clientes/apagamentos?conta=${workspace!.id}`);
    expect(text).toContain(`até o fim do dia ${formatDay(promised)}`);
    for (const hidden of ["Bia", mark, ana.name]) expect(text).not.toContain(hidden);
    expect(await toldTo(bruno)).toEqual(["erasure_requested"]);
  });

  const whole = await read(ana, bia.id);
  await test.step("on the last day the broker can still contest, and everything is there", async () => {
    moveTerm(id, "contest_until", "today");
    await runRoutines(people);
    expect(await erasure(bruno, id)).toMatchObject({ status: "open", contest_until: today(), can_contest: true });
    expect(await read(ana, bia.id)).toEqual(whole);
    expect(await inStorage(ana, await addressOf(ana, `/contact-documents/${file}`))).toBe(200);
    const theirs = await bruno.context.newPage();
    await theirs.goto(`/clientes/${bia.id}`);
    await expect(notice(theirs, wholeCustomer)).toContainText(`Você pode contestar até o fim do dia ${formatDay(today())}.`);
    await expect(notice(theirs, wholeCustomer).getByRole("button", { name: "Contestar" })).toBeVisible();
  });

  await test.step("on the next day the person is gone from the screens, the database and the storage", async () => {
    const secrets = [mark, bia.whatsapp.slice(-9)];
    const before = databaseDump();
    for (const secret of secrets) expect(before).toContain(secret);
    const stored = await addressOf(ana, `/contact-documents/${file}`);
    expect(await inStorage(ana, stored)).toBe(200);
    moveTerm(id, "contest_until", "yesterday");
    // Late even before the routine. The message is another if one that a parallel test started got here first.
    expect((await contest(bruno, id)).status).toBe(409);
    await runRoutines(people);

    expect(await erasure(ana, id)).toMatchObject({ status: "applied", contact_name: null, reason: null, closed_by_id: null });
    expect(await inStorage(ana, stored)).toBe(404);
    const after = databaseDump();
    for (const secret of secrets) expect(after).not.toContain(secret);
    for (const member of [ana, bruno]) {
      const [last] = await noticesOf(member);
      expect([last.kind, last.actor_id ?? null], member.name).toEqual(["erasure_applied", null]);
    }
    expect(await toldTo(bruno)).toEqual(["erasure_requested", "erasure_applied"]);
    expect(await toldTo(ana)).toEqual(["erasure_applied"]);
    expect(await toldTo(caio)).not.toContain("erasure_applied");
    await page.goto("/clientes/apagamentos?situacao=dados-apagados");
    await expect(page.getByRole("heading", { name: `Apagar ${wholeCustomer}` })).toBeVisible();
    await expect(page.getByText(`Dados apagados em ${formatDay(today())}.`)).toBeVisible();
    await expect(page.getByRole("main")).not.toContainText(mark);
    await page.goto(`/clientes/${bia.id}`);
    await expect(page.getByRole("main")).not.toContainText(mark);
  });
});

test("contested without the document, it warns, falls after the last day and the next one needs it", async ({
  context,
  newContext,
}) => {
  const people = await team(context, newContext);
  const { ana, davi, bruno } = people;
  const bia = await register(bruno, "Bia Inventada");
  const id = await ask(ana, bia.id);

  const page = await bruno.context.newPage();
  await page.goto(`/clientes/${bia.id}`);
  await notice(page, wholeCustomer).getByRole("button", { name: "Contestar" }).click();
  const sheet = page.getByRole("dialog", { name: "Contestar o pedido" });
  await sheet.getByLabel("Motivo da contestação").fill("Ela ainda quer comprar");
  await sheet.getByRole("button", { name: "Enviar contestação" }).click();
  await expect(page.getByText("Contestação enviada.")).toBeVisible();
  const { attach_until } = await erasure(ana, id);
  await expect(notice(page, wholeCustomer)).toContainText(`até o fim do dia ${formatDay(attach_until!)}. Se não anexar, nada é apagado.`);
  expect(message(await contest(bruno, id))).toEqual([409, "Você já contestou este pedido."]);
  // The broker goes on working with the customer meanwhile.
  await send(bruno.context, "PATCH", `/contacts/${bia.id}`, { version: bia.version, notes: "Visita no sábado" });
  const whole = await read(ana, bia.id);

  // Past the days to contest, a contested one only waits for the document.
  moveTerm(id, "contest_until", "yesterday");
  await runRoutines(people);
  expect(await erasure(ana, id)).toMatchObject({ status: "open", can_attach: true, attach_needs_password: true });
  moveTerm(id, "attach_until", "today");
  await runRoutines(people);
  await runRoutines(people);
  expect(await erasure(ana, id)).toMatchObject({ status: "open", can_attach: true });
  // Warned once, however many times the routine runs.
  expect(await toldTo(ana)).toEqual(["erasure_contested", "erasure_term_ending"]);
  expect(await toldTo(bruno)).toEqual(["erasure_requested"]);

  moveTerm(id, "attach_until", "yesterday");
  expect((await attach(ana, id, { file: writtenRequest, current_password: ana.password })).status).toBe(409);
  await runRoutines(people);
  expect(await erasure(ana, id)).toMatchObject({ status: "fallen", can_attach: false, can_cancel: false, closed_by_id: null });
  expect(await read(ana, bia.id)).toEqual(whole);
  expect(await toldTo(ana)).toEqual(["erasure_contested", "erasure_term_ending", "erasure_fallen"]);
  expect(await toldTo(bruno)).toEqual(["erasure_requested", "erasure_fallen"]);

  // Neither another manager nor another item goes around it.
  const needed = [409, "O pedido anterior foi contestado. Anexe o pedido escrito da pessoa para pedir de novo."];
  for (const member of [ana, davi]) expect(message(await tryToAsk(member, bia.id)), member.name).toEqual(needed);
  const theirs = await davi.context.newPage();
  await theirs.goto(`/clientes/${bia.id}`);
  await region(theirs, "Dados e privacidade").getByRole("button", { name: "Pedir para apagar" }).click();
  await expect(button(theirs, "Pedido escrito da pessoa: escolher arquivo")).toBeVisible();
  await sendAsking(theirs, davi, writtenRequest);
  const [next] = await erasuresOf(davi);
  expect(next).toMatchObject({ status: "open", requested_by_id: davi.id, attached_by_id: davi.id });
});

test("contested with the document, it is erased only after the days to contest, and only the agency opens it", async ({
  page,
  context,
  newContext,
}) => {
  const people = await team(context, newContext);
  const { ana, davi, bruno, caio } = people;
  const bia = await register(bruno, "Bia Inventada");
  const id = await ask(ana, bia.id);
  await expectWaiting(bruno, 1);
  await expectWaiting(ana, 0);
  expect((await contest(bruno, id)).status).toBe(204);
  await expectWaiting(bruno, 0);
  await expectWaiting(ana, 1);

  await test.step("the document takes no password while the days to contest run", async () => {
    await page.goto(`/clientes/${bia.id}`);
    await notice(page, wholeCustomer).getByRole("button", { name: "Anexar pedido escrito" }).click();
    const sheet = page.getByRole("dialog", { name: "Anexar pedido escrito" });
    await expect(sheet.getByText(/^Nada é apagado antes de/)).toBeVisible();
    await expect(sheet.getByLabel("Senha atual", { exact: true })).toHaveCount(0);
    await sheet.locator("input[type=file]").setInputFiles(writtenRequest);
    await sheet.getByRole("button", { name: "Anexar", exact: true }).click();
    await expect(page.getByText("Pedido escrito anexado.")).toBeVisible();
    await expect(notice(page, wholeCustomer).getByRole("button", { name: /^Abrir pedido escrito/ })).toBeVisible();
  });
  await expectWaiting(ana, 0);
  expect(message(await attach(davi, id))).toEqual([409, "Este pedido já tem o documento."]);

  const path = `/erasure-requests/${id}/attachment`;
  const openings = async () =>
    (await auditRecords(context)).filter(({ action, changes }) => action === "revealed" && JSON.stringify(changes).includes(id)).length;
  await test.step("owner and admin open it; the broker only knows that it is there", async () => {
    for (const member of [ana, davi]) expect(await inStorage(member, await addressOf(member, path)), member.name).toBe(200);
    for (const member of [bruno, caio]) expect((await call(member.context, "POST", `${path}/reveals`)).status, member.name).toBe(403);
    await expect.poll(openings).toBe(2);
    expect(await erasure(bruno, id)).toMatchObject({ attached_by_id: ana.id, can_open_document: false, can_cancel: false, can_attach: false });
    const theirs = await bruno.context.newPage();
    await theirs.goto(`/clientes/${bia.id}`);
    await expect(notice(theirs, wholeCustomer)).toContainText("O pedido escrito foi anexado");
    await expect(notice(theirs, wholeCustomer).getByRole("button")).toHaveCount(0);
  });

  moveTerm(id, "contest_until", "today");
  await runRoutines(people);
  expect((await erasure(ana, id)).status).toBe("open");
  expect((await read(ana, bia.id)).name).toBe(bia.name);

  moveTerm(id, "contest_until", "yesterday");
  await runRoutines(people);
  expect((await erasure(ana, id)).status).toBe("applied");
  expect(await toldTo(bruno)).toEqual(["erasure_requested", "erasure_attached", "erasure_applied"]);
  // Long after the refused ones, which are not openings.
  expect(await openings()).toBe(2);
  // The proof that the person asked outlives the data.
  expect(await inStorage(ana, await addressOf(ana, path))).toBe(200);
});

test("a document sent after the days to contest takes the password, because it erases soon", async ({
  page,
  context,
  newContext,
}) => {
  const people = await team(context, newContext);
  const { ana, bruno } = people;
  const bia = await register(bruno, "Bia Inventada");
  const id = await ask(ana, bia.id);
  expect((await contest(bruno, id)).status).toBe(204);

  // The sheet is open when the term ends: it learns from the refusal, and keeps the file.
  await page.goto(`/clientes/${bia.id}`);
  await notice(page, wholeCustomer).getByRole("button", { name: "Anexar pedido escrito" }).click();
  const sheet = page.getByRole("dialog", { name: "Anexar pedido escrito" });
  await sheet.locator("input[type=file]").setInputFiles(writtenRequest);
  await expect(sheet.getByText(writtenRequest.name)).toBeVisible();
  await expect(sheet.getByLabel("Senha atual", { exact: true })).toHaveCount(0);
  moveTerm(id, "contest_until", "yesterday");

  for (const current_password of ["", "Senha-errada-1!"]) {
    expect(refusal(await attach(ana, id, { file: writtenRequest, current_password }))).toEqual([422, "validation_error", "current_password"]);
  }
  expect((await erasure(ana, id)).attached_at).toBeNull();

  await sheet.getByRole("button", { name: "Anexar", exact: true }).click();
  await expect(sheet.getByLabel("Senha atual", { exact: true })).toHaveAttribute("aria-invalid", "true");
  await expect(sheet.getByText("Ao anexar, os dados são apagados em seguida. Não dá para desfazer.")).toBeVisible();
  await expect(sheet.getByText(writtenRequest.name)).toBeVisible();
  await sheet.getByLabel("Senha atual", { exact: true }).fill(ana.password);
  await sheet.getByRole("button", { name: "Anexar", exact: true }).click();
  await expect(page.getByText("Pedido escrito anexado.")).toBeVisible();
  await runRoutines(people);
  expect((await erasure(ana, id)).status).toBe("applied");
});

test("contesting over a document that has just arrived is refused, and cancelling drops the document", async ({
  context,
  newContext,
}) => {
  const people = await team(context, newContext);
  const { ana, davi, bruno } = people;
  const bia = await register(bruno, "Bia Inventada");
  const id = await ask(ana, bia.id);

  const page = await bruno.context.newPage();
  await page.goto(`/clientes/${bia.id}`);
  await notice(page, wholeCustomer).getByRole("button", { name: "Contestar" }).click();
  const sheet = page.getByRole("dialog", { name: "Contestar o pedido" });
  const typed = "Ela disse que não pediu nada";
  await sheet.getByLabel("Motivo da contestação").fill(typed);
  await expect(sheet.getByRole("button", { name: "Enviar contestação" })).toBeEnabled();
  expect((await attach(davi, id)).status).toBe(204);

  expect(refusal(await contest(bruno, id, false))).toEqual([409, "conflict", null]);
  await sheet.getByRole("button", { name: "Enviar contestação" }).click();
  await expect(sheet.getByText("O pedido escrito da pessoa já foi anexado.")).toBeVisible();
  await expect(sheet.getByLabel("Motivo da contestação")).toHaveValue(typed);
  expect((await erasure(ana, id)).contested_at).toBeNull();
  await sheet.getByRole("button", { name: "Enviar contestação" }).click();
  await expect(page.getByText("Contestação enviada.")).toBeVisible();
  expect(await erasure(ana, id)).toMatchObject({ contest_reason: typed, contested_at: expect.any(String) });

  const path = `/erasure-requests/${id}/attachment`;
  expect((await call(context, "POST", `${path}/reveals`)).status).toBe(200);
  const owner = await context.newPage();
  await owner.goto("/clientes/apagamentos");
  await button(owner, "Cancelar pedido").click();
  await owner.getByRole("alertdialog").getByRole("button", { name: "Cancelar pedido" }).click();
  await expect(owner.getByText("Pedido cancelado. Nada foi apagado.")).toBeVisible();
  expect(await erasure(ana, id)).toMatchObject({ status: "cancelled", attached_at: null, attached_by_id: null, closed_by_id: ana.id });
  expect((await call(context, "POST", `${path}/reveals`)).status).toBe(404);
  expect(message(await cancel(davi, id))).toEqual([409, "Este pedido não vale mais."]);

  // Contested and then cancelled counts as one that fell, and a cancelled one never erases.
  expect(message(await tryToAsk(ana, bia.id))).toEqual([
    409,
    "O pedido anterior foi contestado. Anexe o pedido escrito da pessoa para pedir de novo.",
  ]);
  moveTerm(id, "attach_until", "yesterday");
  await runRoutines(people);
  expect((await erasure(ana, id)).status).toBe("cancelled");
  expect((await read(ana, bia.id)).name).toBe(bia.name);
  expect(await toldTo(bruno)).toEqual(["erasure_requested", "erasure_attached", "erasure_cancelled"]);
});

test("one item goes alone, and the rest of the customer stays", async ({ page, context, newContext }) => {
  const people = await team(context, newContext);
  const { ana, bruno } = people;
  const bia = await register(bruno, "Bia Inventada", { rg: "1234567", profession: "Arquiteta", ...address });
  const { id: deal } = await send<{ id: string }>(bruno.context, "POST", "/deals", {
    contact_id: bia.id,
    intent: "buy",
    property_title: "Casa Inventada",
  });
  const gone = [await upload(bruno, bia.id, "renda.pdf"), await upload(bruno, bia.id, "proposta.pdf", deal)];
  const kept = await upload(bruno, bia.id, "contrato.pdf");
  await page.goto(`/clientes/${bia.id}`);
  await button(page, "Editar Sobre a pessoa").click();
  const editing = page.getByRole("dialog", { name: "Editar Sobre a pessoa" });
  await editing.getByLabel("Profissão (opcional)").fill("");
  await editing.getByRole("button", { name: "Salvar" }).click();
  await editing.getByRole("button", { name: "Pedir para apagar profissão" }).click();
  await sendAsking(page, ana);
  await expect(notice(page, "profissão")).toBeVisible();
  const [{ id: ofBlock, block }] = await erasuresOf(ana);
  expect(block).toBe("profession");
  await askForFile(page, ana, "renda.pdf");
  await expect(notice(page, "um arquivo (Contrato)")).toBeVisible();
  await page.goto(`/negocios/${deal}`);
  await askForFile(page, ana, "proposta.pdf");
  const asked = await erasuresOf(ana);
  expect(asked.flatMap(({ document_id }) => document_id ?? []).sort()).toEqual([...gone].sort());
  const requests = asked.map(({ id }) => id);
  expect(requests).toContain(ofBlock);
  expect(refusal(await tryToAsk(ana, bia.id, { block: "rg", document_id: kept }))).toEqual([422, "validation_error", "target"]);
  const urls: string[] = [];
  for (const id of [...gone, kept]) urls.push(await addressOf(ana, `/contact-documents/${id}`));
  for (const id of requests) moveTerm(id, "contest_until", "yesterday");
  await runRoutines(people);

  for (const id of requests) expect(await erasure(ana, id)).toMatchObject({ status: "applied", contact_name: bia.name });
  expect(await read(ana, bia.id)).toMatchObject({ name: bia.name, rg: { ending: "67" }, profession: null, street: address.street });
  expect(await Promise.all(urls.map((url) => inStorage(ana, url)))).toEqual([404, 404, 200]);
  const files = await get<Schemas["ContactDocumentDto"][]>(context, `/contact-documents?contact_id=${bia.id}`);
  expect(files.map(({ id }) => id)).toEqual([kept]);
});

for (const [when, itemTerm] of [
  ["while its request still waits for the document", "today"],
  ["on the day its request would fall", "yesterday"],
] as const) {
  test(`nobody reads that nothing was erased of an item gone with the whole customer ${when}`, async ({ context, newContext }) => {
    const people = await team(context, newContext);
    const { ana, davi, bruno } = people;
    const bia = await register(bruno, "Bia Inventada", { rg: "1234567" });
    const item = await ask(ana, bia.id, { block: "rg" });
    expect((await contest(bruno, item)).status).toBe(204);
    const whole = await ask(davi, bia.id);
    // One that had already listed the item without the customer would let it fall: only this clock can do that.
    stopRoutines();
    moveTerms([item, "attach_until", itemTerm], [whole, "contest_until", "yesterday"]);
    await runRoutines(people);

    expect((await erasure(ana, whole)).status).toBe("applied");
    for (const member of [ana, davi, bruno]) expect(await toldTo(member), member.name).not.toContain("erasure_fallen");
    for (const member of [ana, bruno]) expect(await toldTo(member), member.name).toContain("erasure_applied");
    expect(await erasure(ana, item)).toMatchObject({ status: "cancelled", closed_by_id: null, reason: null, contest_reason: null });
  });
}

test("each one does only their part, and nobody else learns of a request", async ({ context, newContext }) => {
  const { ana, davi, bruno, caio } = await team(context, newContext);
  const bia = await register(bruno, "Bia Inventada");
  const other = await register(bruno, "Outro Cadastro");
  const id = await ask(ana, bia.id);

  await test.step("a broker never asks, attaches or cancels, and a colleague finds nothing", async () => {
    for (const member of [bruno, caio]) {
      expect((await tryToAsk(member, bia.id)).status, member.name).toBe(403);
      expect((await attach(member, id)).status, member.name).toBe(403);
      expect((await cancel(member, id)).status, member.name).toBe(403);
    }
    expect((await contest(caio, id)).status).toBe(404);
    expect((await handOver(ana, bia.id, caio)).status).toBe(200);
    // In charge of the customer now, but not who brought it.
    expect(await erasuresOf(caio)).toEqual([]);
    expect((await contest(caio, id)).status).toBe(404);
    for (const member of [ana, davi]) expect((await contest(member, id)).status, member.name).toBe(403);
  });

  await test.step("the record waits: it is neither merged nor removed, by anybody", async () => {
    const open = [409, "Há um pedido aberto para apagar dados deste cliente. Espere o fim dele."];
    const { version } = await read(ana, bia.id);
    const merge = { version, other_id: other.id, other_version: other.version };
    expect(message(await call<Failure>(context, "POST", `/contacts/${bia.id}/merge`, merge))).toEqual(open);
    expect(message(await call<Failure>(bruno.context, "DELETE", `/contacts/${bia.id}`))).toEqual(open);
  });

  await test.step("who brought the customer still contests after losing sight of it", async () => {
    const path = `/contacts/${bia.id}/ownership-requests`;
    const { id: passing } = await send<{ id: string }>(context, "POST", path, { reason: "Passa para a casa" });
    const { version } = await read(bruno, bia.id);
    await send(bruno.context, "POST", `/ownership-requests/${passing}/accept`, { version });
    expect((await call(bruno.context, "GET", `/contacts/${bia.id}`)).status).toBe(404);
    expect(await erasure(bruno, id)).toMatchObject({ contact_name: null, reason: null, can_contest: true });
    expect((await contest(bruno, id)).status).toBe(204);
  });

  await test.step("an admin who brought the customer is only the broker of the request", async () => {
    const own = await register(davi, "Cliente do Davi");
    const request = await ask(ana, own.id);
    expect(await erasure(davi, request)).toMatchObject({ can_contest: true, can_attach: false, can_cancel: false });
    expect((await attach(davi, request)).status).toBe(403);
    expect((await cancel(davi, request)).status).toBe(403);
    expect((await contest(davi, request)).status).toBe(204);
  });

  await test.step("what needs no request is still erased at once", async () => {
    const house = await register(bruno, "Cliente da Casa", { ownership: "agency" });
    const mine = await register(ana, "Cliente da Ana");
    for (const { id, name } of [house, mine]) {
      expect(message(await tryToAsk(ana, id)), name).toEqual([409, "Este apagamento não precisa de pedido. Faça direto na ficha."]);
      expect((await get<{ contest_until: string | null }>(context, `/contacts/${id}/anonymize`)).contest_until).toBeNull();
      expect((await call(context, "POST", `/contacts/${id}/anonymize`, { name })).status, name).toBe(204);
    }
  });

  await test.step("another agency finds nothing", async () => {
    const outside = await newContext();
    const stranger = { ...(await signUpAgency(outside, "Eva")), context: outside, id: nobody };
    expect(await erasuresOf(stranger)).toEqual([]);
    const answers = [contest(stranger, id), cancel(stranger, id), attach(stranger, id), tryToAsk(stranger, bia.id)];
    expect((await Promise.all(answers)).map(({ status }) => status)).toEqual([404, 404, 404, 404]);
    expect((await call(outside, "POST", `/erasure-requests/${id}/attachment/reveals`)).status).toBe(404);
  });
});

test("a closed deal keeps the data, asked before or after it", async ({ context, newContext }) => {
  const people = await team(context, newContext);
  const { ana, bruno } = people;
  const bia = await register(bruno, "Bia Inventada", { document: { type: "cpf", value: newCpf() }, rg: "1234567", ...address });
  const request = await ask(ana, bia.id);
  const { id: deal } = await send<{ id: string }>(bruno.context, "POST", "/deals", {
    contact_id: bia.id,
    intent: "buy",
    property_title: "Casa Inventada",
    value_cents: 30_000_000,
  });
  const { version } = await get<Schemas["DealDto"]>(bruno.context, `/deals/${deal}`);
  await send(bruno.context, "POST", `/deals/${deal}/close`, {
    version,
    closed_on: today(),
    property_title: "Casa Inventada",
    sale_value_cents: 30_000_000,
    fee: { amount_cents: 900_000 },
  });
  const item = await tryToAsk(ana, bia.id, { block: "rg" });
  expect([item.status, item.body.data]).toEqual([200, { id: null, closed_on: today(), allowed_on: expect.any(String) }]);

  moveTerm(request, "contest_until", "yesterday");
  await runRoutines(people);
  expect(await erasure(ana, request)).toMatchObject({ status: "open", retained_until: item.body.data.allowed_on });
  expect(await read(ana, bia.id)).toMatchObject({ name: bia.name, rg: { ending: "67" } });
  const page = await context.newPage();
  await page.goto("/clientes/apagamentos");
  await expect(page.getByText(`Eles só podem ser apagados a partir de ${formatDay(item.body.data.allowed_on!)}.`)).toBeVisible();

  // One that only waits for the law does not stop the broker from removing the customer.
  const [stage] = await get<Schemas["StageDto"][]>(bruno.context, "/stages");
  const { version: closed } = await get<Schemas["DealDto"]>(bruno.context, `/deals/${deal}`);
  await send(bruno.context, "POST", `/deals/${deal}/reopen`, { version: closed, reason: "De novo", stage_id: stage.id });
  await send(bruno.context, "DELETE", `/deals/${deal}`);
  await send(bruno.context, "DELETE", `/contacts/${bia.id}`);
  expect(await erasure(ana, request)).toMatchObject({ status: "open", retained_until: item.body.data.allowed_on, is_contact_removed: true });
  await page.reload();
  await expect(page.getByRole("main").getByText(bia.name)).toBeVisible();
  await expect(page.getByRole("main").getByRole("link", { name: bia.name })).toHaveCount(0);
});

test("removing the customer of a broker first does not skip the request, nor what the broker is told", async ({
  page,
  context,
  newContext,
}) => {
  const people = await team(context, newContext);
  const { ana, davi, bruno, caio } = people;
  const mark = unique();
  const bia = await register(bruno, `Bia Inventada ${mark}`, { notes: `Observação ${mark}` });
  const house = await register(bruno, "Cliente da Casa", { ownership: "agency" });
  for (const { id } of [bia, house]) await send(bruno.context, "DELETE", `/contacts/${id}`);
  const removedPeople = () => get<Schemas["RemovedContactDto"][]>(context, "/contacts/removed");
  const rowOf = (name: string) => page.getByRole("row").filter({ hasText: name });

  await test.step("nobody erases it at once, by the screen or by the API", async () => {
    expect((await removedPeople()).map(({ id, takes_a_request }) => [id, takes_a_request])).toEqual([
      [house.id, false],
      [bia.id, true],
    ]);
    for (const member of [ana, davi]) {
      const atOnce = await call<Failure>(member.context, "POST", `/contacts/${bia.id}/anonymize`, { name: bia.name });
      expect(message(atOnce), member.name).toEqual([409, needsRequest]);
    }
    for (const member of [bruno, caio]) expect((await tryToAsk(member, bia.id)).status, member.name).toBe(403);
    expect(message(await tryToAsk(ana, house.id))).toEqual([409, "Este apagamento não precisa de pedido. Faça direto na ficha."]);
    await page.goto("/clientes/removidos");
    await expect(rowOf(house.name).getByRole("button", { name: /^Anonimizar/ })).toBeVisible();
    await expect(rowOf(house.name).getByRole("button", { name: /^Pedir para apagar/ })).toHaveCount(0);
    await expect(rowOf(bia.name).getByRole("button", { name: `Pedir para apagar dados de ${bia.name}, WhatsApp final` })).toBeVisible();
    await expect(rowOf(bia.name).getByRole("button", { name: /^Anonimizar/ })).toHaveCount(0);
  });

  const theirs = await bruno.context.newPage();
  await test.step("the broker is told that it was exported, with no record to open", async () => {
    await send(context, "POST", `/contacts/${bia.id}/exports`);
    const told = await noticesOf(bruno);
    expect(told.map(({ kind, actor_id }) => [kind, actor_id])).toEqual([["contact_exported", ana.id]]);
    expect(told[0].about).toMatchObject({ contact_name: bia.name, is_contact_removed: true });
    await theirs.goto("/clientes/avisos");
    await expect(theirs.getByRole("main").getByText("Dados do cliente exportados")).toBeVisible();
    await expect(theirs.getByRole("main").getByText(bia.name)).toBeVisible();
    await expect(theirs.getByRole("main").getByRole("link", { name: bia.name })).toHaveCount(0);
  });

  await test.step("the owner asks on the list, and the broker contests it, though the record is gone", async () => {
    await rowOf(bia.name).getByRole("button", { name: /^Pedir para apagar/ }).click();
    await sendAsking(page, ana);
    await expect(rowOf(bia.name).getByText("Pedido em aberto")).toBeVisible();
    await expect(rowOf(bia.name).getByRole("button", { name: /^(Pedir para apagar|Anonimizar)/ })).toHaveCount(0);
    expect((await removedPeople()).map(({ id, has_open_request }) => [id, has_open_request])).toEqual([
      [house.id, false],
      [bia.id, true],
    ]);
    const [{ id }] = await erasuresOf(ana);
    expect(await erasure(bruno, id)).toMatchObject({ contact_name: bia.name, is_contact_removed: true, can_contest: true, block: null, document_id: null });
    expect(await toldTo(bruno)).toEqual(["erasure_requested"]);
    await theirs.goto("/clientes/apagamentos");
    await expect(theirs.getByRole("heading", { name: `Apagar ${wholeCustomer}` })).toBeVisible();
    await expect(theirs.getByRole("main").getByText(bia.name)).toBeVisible();
    await expect(theirs.getByRole("main").getByRole("link", { name: bia.name })).toHaveCount(0);
    await button(theirs, "Contestar").click();
    const sheet = theirs.getByRole("dialog", { name: "Contestar o pedido" });
    await sheet.getByLabel("Motivo da contestação").fill("Ela ainda quer comprar");
    await sheet.getByRole("button", { name: "Enviar contestação" }).click();
    await expect(theirs.getByText("Contestação enviada.")).toBeVisible();
  });

  await test.step("with the document, it is erased only after the days to contest", async () => {
    const [{ id }] = await erasuresOf(ana);
    expect((await attach(ana, id)).status).toBe(204);
    moveTerm(id, "contest_until", "today");
    await runRoutines(people);
    expect((await erasure(ana, id)).status).toBe("open");
    expect((await removedPeople()).map(({ id }) => id)).toContain(bia.id);
    expect(databaseDump()).toContain(mark);

    moveTerm(id, "contest_until", "yesterday");
    await runRoutines(people);
    expect(await erasure(ana, id)).toMatchObject({ status: "applied", contact_name: null, reason: null });
    expect((await removedPeople()).map(({ id }) => id)).toEqual([house.id]);
    expect(databaseDump()).not.toContain(mark);
    expect(await toldTo(bruno)).toEqual(["erasure_requested", "erasure_attached", "erasure_applied"]);
    await page.goto("/clientes/removidos");
    await expect(rowOf(house.name)).toBeVisible();
    await expect(page.getByRole("main")).not.toContainText(mark);
  });
});

test("in an individual account nothing changes: it is erased at once, and there is nothing to ask", async ({ page, context }) => {
  const owner = { ...(await signUpOwner(context, "Ana")), context, id: nobody };
  const bia = await send<Schemas["ContactDto"]>(context, "POST", "/contacts", { name: "Bia Inventada", whatsapp: newPhone() });
  expect((await tryToAsk(owner, bia.id)).status).toBe(403);
  expect((await call(context, "GET", "/erasure-requests")).status).toBe(403);
  expect((await get<{ contest_until: string | null }>(context, `/contacts/${bia.id}/anonymize`)).contest_until).toBeNull();

  const asked: string[] = [];
  page.on("request", (request) => {
    if (request.url().includes("erasure-requests")) asked.push(request.url());
  });
  await page.goto(`/clientes/${bia.id}`);
  await expect(heading(page, bia.name)).toBeVisible();
  await expect(region(page, "Dados e privacidade").getByRole("button", { name: "Anonimizar" })).toBeVisible();
  await expect(region(page, "Dados e privacidade").getByRole("button", { name: "Pedir para apagar" })).toHaveCount(0);
  await region(page, "Dados e privacidade").getByRole("button", { name: "Anonimizar" }).click();
  const sheet = page.getByRole("dialog");
  await sheet.getByRole("textbox").fill(bia.name);
  await sheet.getByRole("button", { name: "Anonimizar" }).click();
  await expect(page.getByText("Dados apagados.")).toBeVisible();
  expect((await get<Schemas["ContactDto"]>(context, `/contacts/${bia.id}`)).name).toBe("Pessoa removida");
  await page.goto("/clientes/apagamentos");
  await expect(page.getByText("Acesso não permitido")).toBeVisible();
  expect(asked).toEqual([]);
});
