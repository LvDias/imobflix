import type { Page } from "@playwright/test";
import { cpf, handOver, read, register, team, type Contact, type Failure, type Member } from "./agency";
import { newCpf } from "./stack";
import {
  auditRecords,
  button,
  call,
  expect,
  get,
  heading,
  joinAccount,
  newPhone,
  region,
  send,
  signUpAgency,
  signUpOwner,
  test,
  watchFor,
  type Schemas,
} from "./test";

type Request = Schemas["OwnershipRequestDto"];
type Verb = "accept" | "refuse" | "cancel";
type Answer = { status: number; body: Failure | undefined };

test.describe.configure({ timeout: 180_000 });

const noLongerValid = "Este pedido não vale mais.";
const attendance = (page: Page) => region(page, "Atendimento");

const ask = ({ context }: Member, contactId: string, reason: string | null = null) =>
  call<Failure & { data: { id: string } }>(context, "POST", `/contacts/${contactId}/ownership-requests`, { reason });

async function opened(member: Member, contactId: string, reason?: string) {
  const { status, body } = await ask(member, contactId, reason);
  expect(status, JSON.stringify(body)).toBe(201);
  return body.data.id;
}

const answer = ({ context }: Member, id: string, verb: Verb, version = 1) =>
  call<Failure | undefined>(context, "POST", `/ownership-requests/${id}/${verb}`, verb === "accept" ? { version } : undefined);

const said = ({ status, body }: Answer) => [status, body?.error.code, body?.error.message];

const requestsOf = ({ context }: Member, query = "") =>
  get<Request[]>(context, `/ownership-requests?per_page=100${query}`);

const history = async ({ context }: Member, contactId: string) =>
  JSON.stringify(await get<unknown[]>(context, `/contacts/${contactId}/timeline`));

/** What the owner sees of a customer without the request about it. */
async function originOf(owner: Member, contactId: string) {
  const { origin, version } = await read(owner, contactId);
  return { ownership: origin?.ownership, owner: origin?.owner_id ?? null, assignee: origin?.assignee_id ?? null, version };
}

async function openRecord(member: Member, contactId: string) {
  const page = await member.context.newPage();
  await page.goto(`/clientes/${contactId}#atendimento`);
  await expect(attendance(page)).toBeVisible();
  return page;
}

test("the four ways to ask: only the other side answers, only who asked cancels, and nothing changes before", async ({
  context,
  newContext,
}) => {
  const people = await team(context, newContext);
  const { ana, davi, bruno, caio } = people;
  const everyone = Object.values(people);
  const ways = [
    { name: "Bia do Bruno", of: bruno, asks: bruno, answers: [ana, davi], stranger: caio, accepts: davi },
    { name: "Beto do Bruno", of: bruno, asks: ana, answers: [bruno], stranger: caio, accepts: bruno },
    { name: "Berta da Casa", of: null, inCharge: caio, asks: caio, answers: [ana, davi], stranger: bruno, accepts: ana },
    { name: "Breno da Casa", of: null, inCharge: caio, asks: davi, answers: [caio], stranger: bruno, accepts: caio },
  ];

  for (const { name, of, inCharge, asks, answers, stranger, accepts } of ways) {
    await test.step(`${name}, asked by ${asks.name}`, async () => {
      const reason = `Motivo de ${name}`;
      const { id } = await register(of ?? ana, name, { ownership: of ? "me" : "agency" });
      if (inCharge) expect((await handOver(ana, id, inCharge)).status).toBe(200);
      const before = await originOf(ana, id);
      expect((await ask(stranger, id)).status).toBe(404);

      for (const [verb, who, status] of [
        ["cancel", asks, "cancelled"],
        ["refuse", answers.at(-1)!, "refused"],
      ] as const) {
        const request = await opened(asks, id, reason);
        for (const member of everyone) {
          const [mine] = (await requestsOf(member, "&status=open")).filter((item) => item.id === request);
          const mayAnswer = answers.includes(member);
          const why = `${member.name}, ${name}`;
          expect([mine?.can_answer, mine?.can_cancel], why).toEqual(
            member === stranger ? [undefined, undefined] : [mayAnswer, member === asks],
          );
          const waiting = await requestsOf(member, "&answerable=true");
          expect(waiting.map((item) => item.id), why).toEqual(mayAnswer ? [request] : []);
          const denied = member === stranger ? 404 : 403;
          if (!mayAnswer) {
            expect((await answer(member, request, "accept", before.version)).status, why).toBe(denied);
            expect((await answer(member, request, "refuse")).status, why).toBe(denied);
          }
          if (member !== asks) expect((await answer(member, request, "cancel")).status, why).toBe(denied);
        }
        expect(await originOf(ana, id)).toEqual(before);
        expect((await answer(who, request, verb)).status).toBe(204);
        const [ended] = (await requestsOf(ana)).filter((item) => item.id === request);
        expect([ended.status, ended.answered_by_id, ended.reason]).toEqual([status, who.id, reason]);
        expect(await originOf(ana, id)).toEqual(before);
      }

      const [asking, answering] = [await openRecord(asks, id), await openRecord(accepts, id)];
      await button(asking, "Pedir mudança de quem trouxe").click();
      const sheet = asking.getByRole("dialog", { name: "Mudar quem trouxe" });
      await sheet.getByLabel("Motivo (opcional)").fill(reason);
      await sheet.getByRole("button", { name: "Enviar pedido" }).click();
      const to = of ? "a imobiliária" : inCharge!.name;
      await expect(heading(asking, new RegExp(`^Pedido para passar o cliente para ${to}`), 3)).toBeFocused();
      await expect(button(asking, "Cancelar pedido")).toBeVisible();
      for (const label of ["Aceitar", "Recusar", "Pedir mudança de quem trouxe"]) await expect(button(asking, label)).toHaveCount(0);
      expect(await originOf(ana, id)).toEqual(before);

      await answering.reload();
      await expect(attendance(answering).getByText(`Motivo: ${reason}`)).toBeVisible();
      await expect(button(answering, "Cancelar pedido")).toHaveCount(0);
      await button(answering, "Aceitar").click();
      const dialog = answering.getByRole("alertdialog", { name: `Passar o cliente para ${to}` });
      await dialog.getByRole("button", { name: "Aceitar pedido" }).click();
      await expect(answering.getByText("Pedido aceito.", { exact: true })).toBeVisible();
      expect(await originOf(ana, id)).toEqual({
        ownership: of ? "agency" : "broker",
        owner: of ? null : inCharge!.id,
        assignee: before.assignee,
        version: before.version + 1,
      });

      if (!of) {
        const reviews = await get<Schemas["OwnershipReviewDto"][]>(context, "/contacts/ownership-reviews?per_page=100");
        expect(reviews.map(({ contact_id }) => contact_id)).not.toContain(id);
      }
      const timeline = await history(ana, id);
      for (const status of ["cancelled", "refused", "accepted"]) expect(timeline).toContain(`"status":"${status}"`);
      expect(timeline.match(/"ownership_requested"/g)).toHaveLength(3);
      expect(timeline).not.toContain(reason);
      const audited = async () =>
        (await auditRecords(context)).filter(
          ({ entity_id, changes }) => entity_id === id && JSON.stringify(changes).includes('"ownership_request"'),
        );
      await expect.poll(async () => (await audited()).length).toBe(6);
      expect(JSON.stringify(await audited())).not.toContain(reason);
      await asking.close();
      await answering.close();
    });
  }
});

test("nobody answers their own request, not even an admin, and one that nobody could answer is not opened", async ({
  context,
  newContext,
}) => {
  const { ana, davi, bruno } = await team(context, newContext);
  await test.step("an admin who brought the customer", async () => {
    const { id, version } = await register(davi, "Bia do Davi");
    const request = await opened(davi, id);
    for (const verb of ["accept", "refuse"] as const) expect((await answer(davi, request, verb, version)).status).toBe(403);
    const page = await openRecord(davi, id);
    await expect(button(page, "Cancelar pedido")).toBeVisible();
    await expect(button(page, "Aceitar")).toHaveCount(0);
    await expect(attendance(page).getByText("Esperando a resposta de outro administrador ou do titular.")).toBeVisible();
    expect((await answer(ana, request, "accept", version)).status).toBe(204);
    expect((await originOf(ana, id)).ownership).toBe("agency");
  });

  await test.step("one request at a time, and none without somebody in charge", async () => {
    const { id } = await register(bruno, "Beto do Bruno");
    const both = await Promise.all([ask(bruno, id), ask(ana, id)]);
    expect(both.map(({ status }) => status).sort()).toEqual([201, 409]);
    expect(said(both.find(({ status }) => status === 409)!)).toEqual([409, "refused", "Já existe um pedido aberto para este cliente."]);
    expect(await requestsOf(ana, "&status=open")).toHaveLength(1);

    const house = await register(ana, "Berta da Casa", { ownership: "agency" });
    expect((await handOver(ana, house.id, null)).status).toBe(200);
    expect(said(await ask(ana, house.id))).toEqual([409, "refused", "Escolha um responsável por este cliente antes de pedir."]);
  });
});

test("an owner with no other admin has nobody to ask", async ({ context, page }) => {
  await signUpAgency(context, "Elisa");
  const contact = await send<Contact>(context, "POST", "/contacts", { name: "Bia da Elisa", whatsapp: newPhone(), ownership: "me" });
  await page.goto(`/clientes/${contact.id}`);
  await button(page, "Pedir mudança de quem trouxe").click();
  await button(page, "Enviar pedido").click();
  await expect(page.getByRole("dialog").getByText("Precisa de outro administrador para responder.")).toBeVisible();
  expect(await get<Request[]>(context, "/ownership-requests")).toEqual([]);
});

test("of two answers at the same moment one counts, and the other is told so", async ({ context, newContext }) => {
  const { ana, davi, bruno } = await team(context, newContext);
  const races: [string, [Member, Verb], [Member, Verb]][] = [
    ["Aceitar e aceitar", [ana, "accept"], [davi, "accept"]],
    ["Aceitar e recusar", [ana, "accept"], [davi, "refuse"]],
    ["Recusar e aceitar", [ana, "refuse"], [davi, "accept"]],
    ["Aceitar e cancelar", [ana, "accept"], [bruno, "cancel"]],
  ];
  const outcome = { accept: "accepted", refuse: "refused", cancel: "cancelled" };
  for (const [name, ...sides] of races) {
    await test.step(name, async () => {
      const { id, version } = await register(bruno, name);
      const request = await opened(bruno, id);
      const answers = await Promise.all(sides.map(([member, verb]) => answer(member, request, verb, version)));
      expect(answers.map(({ status }) => status).sort()).toEqual([204, 409]);
      const won = answers[0].status === 204 ? 0 : 1;
      expect(said(answers[1 - won])).toEqual([409, "refused", noLongerValid]);
      const [ended] = (await requestsOf(ana)).filter((item) => item.id === request);
      const [winner, verb] = sides[won];
      expect([ended.status, ended.answered_by_id]).toEqual([outcome[verb], winner.id]);
      expect((await originOf(ana, id)).ownership).toBe(verb === "accept" ? "agency" : "broker");
      expect((await history(ana, id)).match(/"ownership_answered"/g)).toHaveLength(1);
    });
  }

  await test.step("the page left behind says it, and offers nothing more", async () => {
    const { id } = await register(bruno, "Bia do Bruno");
    const request = await opened(bruno, id);
    const page = await openRecord(davi, id);
    await button(page, "Recusar").click();
    expect((await answer(ana, request, "refuse")).status).toBe(204);
    await page.getByRole("alertdialog").getByRole("button", { name: "Recusar pedido" }).click();
    await expect(attendance(page).getByText(noLongerValid)).toBeVisible();
    await expect(button(page, "Recusar")).toHaveCount(0);
  });

  await test.step("a request cancelled under an open question closes it and says why", async () => {
    const { id } = await register(bruno, "Beto do Bruno");
    for (const [label, question, confirm] of [
      ["Aceitar", "Passar o cliente para a imobiliária?", "Aceitar pedido"],
      ["Recusar", "Recusar o pedido?", "Recusar pedido"],
    ]) {
      const request = await opened(bruno, id);
      const page = await openRecord(davi, id);
      await button(page, label).click();
      const dialog = page.getByRole("alertdialog", { name: question });
      await expect(dialog.getByRole("button", { name: confirm })).toBeEnabled();
      expect((await answer(bruno, request, "cancel")).status).toBe(204);
      await page.evaluate(() => document.dispatchEvent(new Event("visibilitychange", { bubbles: true })));
      await expect(attendance(page).getByText(noLongerValid)).toBeVisible();
      await expect(dialog).toHaveCount(0);
      await expect(button(page, label)).toHaveCount(0);
      await page.close();
    }
  });
});

test("a broker accepts with somebody else in charge, loses the customer, and Voltar does not bring it back", async ({
  context,
  newContext,
}) => {
  const { ana, bruno, caio } = await team(context, newContext);
  const { id } = await register(bruno, "Bia Inventada");
  expect((await handOver(ana, id, caio)).status).toBe(200);
  const request = await opened(ana, id, "Combinado na reunião");
  // Who attends the customer without being a side reads that there is a request nowhere but in the history.
  expect((await read(caio, id)).origin?.open_request ?? null).toBeNull();
  expect(await requestsOf(caio)).toEqual([]);
  expect((await ask(caio, id)).status).toBe(403);
  for (const verb of ["accept", "refuse", "cancel"] as const) expect((await answer(caio, request, verb)).status).toBe(404);

  const page = await bruno.context.newPage();
  const wasSeen = await watchFor(page, "Bia Inventada");
  await page.goto("/");
  await region(page, "Pedidos para responder (1)").getByRole("link", { name: "Bia Inventada" }).click();
  await expect(attendance(page)).toBeVisible();
  await page.getByRole("link", { name: "Clientes", exact: true }).first().click();
  await page.getByRole("link", { name: "Pedidos sobre quem trouxe, 1 para responder" }).click();
  await page.getByRole("link", { name: "Responder ao pedido de Bia Inventada" }).click();
  await button(page, "Aceitar").click();
  const dialog = page.getByRole("alertdialog", { name: "Passar o cliente para a imobiliária?" });
  await expect(dialog.getByText("Você deixa de ver este cliente na hora.")).toBeVisible();
  await page.evaluate(() => {
    const look = () => {
      if (document.body.innerText.includes("Não encontramos este cliente")) sessionStorage.setItem("not-found", "shown");
    };
    new MutationObserver(look).observe(document.body, { childList: true, subtree: true, characterData: true });
  });
  await dialog.getByRole("button", { name: "Aceitar pedido" }).click();

  await expect(page).toHaveURL(/\/clientes$/);
  await expect(page.getByText("Pedido aceito. O cliente agora é da imobiliária, e você não vê mais o cadastro.")).toBeVisible();
  await expect(heading(page, "Clientes")).toBeVisible();
  await expect(page.getByText("Bia Inventada")).toHaveCount(0);
  expect(await page.evaluate(() => sessionStorage.getItem("not-found"))).toBeNull();
  expect(await wasSeen()).toBe(true);

  await page.goBack();
  await expect(heading(page, "Pedidos sobre quem trouxe")).toBeVisible();
  await expect(page.getByText("Nenhum pedido em aberto")).toBeVisible();
  await expect(page.getByText("Bia Inventada")).toHaveCount(0);
  await page.goBack();
  await expect(heading(page, "Clientes")).toBeVisible();
  await page.goBack();
  await expect(page).toHaveURL(new RegExp(`/clientes/${id}`));
  await expect(heading(page, "Não encontramos este cliente")).toBeVisible();
  await expect(page.getByText("Bia Inventada")).toHaveCount(0);
  expect(await wasSeen()).toBe(false);

  await page.goto("/clientes/pedidos?situacao=todos");
  await page.getByLabel("Situação").selectOption({ label: "Aceitos" });
  await expect(page.getByText("Cliente que você não atende mais")).toBeVisible();
  await expect(page.getByText(`Aceito por ${bruno.name}`)).toBeVisible();
  await expect(page.getByText(/Combinado na reunião/)).toHaveCount(0);
  const [mine] = await requestsOf(bruno);
  expect([mine.status, mine.contact_name ?? null, mine.reason ?? null]).toEqual(["accepted", null, null]);
  for (const path of ["", "/timeline"]) expect((await call(bruno.context, "GET", `/contacts/${id}${path}`)).status).toBe(404);
  expect(await originOf(ana, id)).toMatchObject({ ownership: "agency", owner: null, assignee: caio.id });
  expect((await read(caio, id)).name).toBe("Bia Inventada");
});

test("what was not on the screen is not accepted", async ({ context, newContext }) => {
  const { ana, davi, bruno, caio } = await team(context, newContext);
  const { id, version } = await register(bruno, "Bia Inventada");
  const request = await opened(ana, id);
  const page = await openRecord(bruno, id);
  await button(page, "Aceitar").click();
  const dialog = page.getByRole("alertdialog", { name: "Passar o cliente para a imobiliária?" });
  await expect(dialog.getByText("Você continua como responsável e continua vendo o cadastro.")).toBeVisible();
  await expect(dialog.getByRole("button", { name: "Aceitar pedido" })).toBeEnabled();
  expect((await handOver(davi, id, caio)).status).toBe(200);
  await dialog.getByRole("button", { name: "Aceitar pedido" }).click();
  await expect(attendance(page).getByText("O cliente mudou. Confira e tente de novo.")).toBeVisible();
  expect(await originOf(ana, id)).toMatchObject({ ownership: "broker", owner: bruno.id, assignee: caio.id });
  const stale = await answer(bruno, request, "accept", version);
  expect([stale.status, stale.body?.error.code]).toEqual([409, "conflict"]);
  expect((await call(bruno.context, "POST", `/ownership-requests/${request}/accept`, {})).status).toBe(422);
  await button(page, "Aceitar").click();
  await expect(dialog.getByText("Você deixa de ver este cliente na hora.")).toBeVisible();
  await dialog.getByRole("button", { name: "Cancelar" }).click();
  expect((await requestsOf(ana, "&status=open")).map((item) => item.id)).toEqual([request]);
});

test("a repeated customer the broker does not see looks like any request the system cancelled", async ({
  context,
  newContext,
}) => {
  const { ana, davi, bruno, caio } = await team(context, newContext);
  const document = newCpf();
  const repeated = await register(bruno, "Bia do Bruno", cpf(document));
  expect((await handOver(ana, repeated.id, caio)).status).toBe(200);

  const other = await register(ana, "Breno da Casa", { ownership: "agency" });
  expect((await handOver(ana, other.id, bruno)).status).toBe(200);
  const lost = await opened(davi, other.id);
  expect((await handOver(ana, other.id, caio)).status).toBe(200);

  // The manager sees both and could not ask with the two there: the second one arrives later.
  const hidden = await opened(davi, repeated.id);
  const house = await register(ana, "Berta da Casa", { ownership: "agency", ...cpf(document) });
  expect((await handOver(ana, house.id, caio)).status).toBe(200);
  const { version } = await read(bruno, repeated.id);
  const refused = await answer(bruno, hidden, "accept", version);
  expect(said(refused)).toEqual([409, "refused", noLongerValid]);
  expect(refused).toEqual(await answer(bruno, lost, "accept", 1));
  expect(await originOf(ana, repeated.id)).toMatchObject({ ownership: "broker", owner: bruno.id, assignee: caio.id });
  const ended = await requestsOf(bruno);
  expect(ended.map(({ status, answered_by_id }) => [status, answered_by_id ?? null])).toEqual([
    ["cancelled", null],
    ["cancelled", null],
  ]);
  const told = await get<Schemas["TimelineEntryDto"][]>(bruno.context, `/contacts/${repeated.id}/timeline`);
  const [cancelled] = told.filter((entry) => entry.type === "history" && entry.change.kind === "ownership_answered");
  expect([cancelled?.id, cancelled?.author ?? null]).toEqual([expect.any(String), null]);
  const page = await bruno.context.newPage();
  await page.goto("/clientes/pedidos");
  await page.getByLabel("Situação").selectOption({ label: "Cancelados" });
  await expect(page.getByText(/^Cancelado pelo sistema em /)).toHaveCount(2);
  for (const text of [JSON.stringify(told), await page.locator("main").innerText()]) {
    expect(text).not.toContain("Berta");
    expect(text).not.toContain("repeated");
  }
});

test("nobody but the broker removes the customer they brought or its deals, until the broker gives it up", async ({
  context,
  newContext,
}) => {
  const { ana, davi, bruno, caio } = await team(context, newContext);
  const contactRefusal = [409, "refused", "Este cliente foi trazido por outra pessoa. Só ela pode remover."];
  const dealRefusal = [409, "refused", "O cliente deste negócio foi trazido por outra pessoa. Só ela pode remover."];
  const remove = ({ context }: Member, path: string) => call<Failure | undefined>(context, "DELETE", path);
  const deal = (member: Member, contact_id: string) =>
    send<{ id: string }>(member.context, "POST", "/deals", { contact_id, intent: "buy" });

  const contact = await register(bruno, "Bia do Bruno");
  expect((await handOver(ana, contact.id, caio)).status).toBe(200);
  await test.step("the customer", async () => {
    for (const member of [ana, davi, caio]) {
      expect(said(await remove(member, `/contacts/${contact.id}`)), member.name).toEqual(contactRefusal);
    }
    const waiting = await opened(ana, contact.id);
    expect(said(await remove(ana, `/contacts/${contact.id}`))).toEqual(contactRefusal);
    expect((await answer(ana, waiting, "cancel")).status).toBe(204);
    const page = await openRecord(davi, contact.id);
    await button(page, "Remover cliente").click();
    await page.getByRole("alertdialog").getByRole("button", { name: "Remover" }).click();
    await expect(page.getByRole("alert").filter({ hasText: "Só ela pode remover." })).toBeVisible();
    expect((await read(bruno, contact.id)).name).toBe("Bia do Bruno");
  });

  const sold = await deal(bruno, contact.id);
  await test.step("the deal, and a customer of the agency put before theirs", async () => {
    const { version, parties } = await get<Schemas["DealDto"]>(bruno.context, `/deals/${sold.id}`);
    const assignee_ids = [bruno.id, caio.id];
    await send(bruno.context, "PATCH", `/deals/${sold.id}`, { version, assignee_ids });
    for (const member of [ana, davi, caio]) {
      expect(said(await remove(member, `/deals/${sold.id}`)), member.name).toEqual(dealRefusal);
    }
    const page = await davi.context.newPage();
    await page.goto(`/negocios/${sold.id}`);
    await button(page, "Remover negócio").click();
    await page.getByRole("alertdialog").getByRole("button", { name: "Remover negócio" }).click();
    await expect(page.getByText(dealRefusal[2] as string)).toBeVisible();

    const house = await register(ana, "Berta da Casa", { ownership: "agency" });
    expect((await handOver(ana, house.id, bruno)).status).toBe(200);
    const { version: now } = await get<Schemas["DealDto"]>(ana.context, `/deals/${sold.id}`);
    const [{ role }] = parties;
    for (const member of [ana, bruno]) {
      const body = { version: now, parties: [{ contact_id: house.id, role }] };
      const swapped = await call<Failure>(member.context, "PATCH", `/deals/${sold.id}`, body);
      expect([swapped.status, swapped.body.error.code], member.name).toEqual([409, "refused"]);
      expect(swapped.body.error.message).toMatch(/^O cliente principal deste negócio não pode passar a ser um cliente de outra origem\./);
    }
    expect((await get<Schemas["DealDto"]>(bruno.context, `/deals/${sold.id}`)).parties[0].contact_id).toBe(contact.id);
  });

  await test.step("no merge while a request is open", async () => {
    const [kept, repeated] = [await register(bruno, "Beto do Bruno"), await register(bruno, "Beto Repetido")];
    const request = await opened(ana, repeated.id);
    const merge = async () => {
      const [one, two] = [await read(bruno, kept.id), await read(bruno, repeated.id)];
      const body = { version: one.version, other_id: two.id, other_version: two.version };
      return call<Failure>(bruno.context, "POST", `/contacts/${one.id}/merge`, body);
    };
    const refused = await merge();
    expect([refused.status, refused.body.error.message]).toEqual([
      409,
      "Há um pedido aberto para mudar quem trouxe este cliente. Responda ou cancele o pedido antes de unir.",
    ]);
    expect((await answer(ana, request, "cancel")).status).toBe(204);
    expect((await merge()).status).toBeLessThan(300);
  });

  await test.step("the broker removes theirs, and the agency removes what the broker gave it", async () => {
    expect((await remove(bruno, `/deals/${sold.id}`)).status).toBe(200);
    const second = await deal(bruno, contact.id);
    const { version } = await read(ana, contact.id);
    expect((await answer(bruno, await opened(ana, contact.id), "accept", version)).status).toBe(204);
    expect((await remove(davi, `/deals/${second.id}`)).status).toBe(200);
    expect((await remove(ana, `/contacts/${contact.id}`)).status).toBe(200);
    const own = await register(bruno, "Breno do Bruno");
    expect((await remove(bruno, `/contacts/${own.id}`)).status).toBe(200);
  });
});

test("an individual account has no request and no notice, on the screens or in the API", async ({ context, newContext }) => {
  await signUpOwner(context, "Ana");
  const broker = await newContext();
  await joinAccount(context, broker, "Bruno", "broker");
  const contact = await send<Contact>(broker, "POST", "/contacts", { name: "Bia Inventada", whatsapp: newPhone() });
  for (const member of [context, broker]) {
    const page = await member.newPage();
    const asked: string[] = [];
    page.on("request", (request) => asked.push(new URL(request.url()).pathname));
    await page.goto("/", { waitUntil: "networkidle" });
    await expect(page.getByText(/Pedidos para responder|Avisos novos/)).toHaveCount(0);
    await page.goto("/clientes", { waitUntil: "networkidle" });
    await expect(page.getByRole("link", { name: "Bia Inventada" })).toBeVisible();
    await expect(page.getByRole("link", { name: /^(Pedidos|Avisos) sobre/ })).toHaveCount(0);
    await page.goto(`/clientes/${contact.id}`, { waitUntil: "networkidle" });
    await expect(region(page, "Contato")).toBeVisible();
    await expect(page.getByRole("button", { name: /Pedir mudança/ })).toHaveCount(0);
    for (const path of ["/clientes/pedidos", "/clientes/avisos"]) {
      await page.goto(path, { waitUntil: "networkidle" });
      await expect(page.getByText("Acesso não permitido")).toBeVisible();
    }
    expect(asked).toContain(`/api/contacts/${contact.id}`);
    expect(asked.filter((path) => /ownership-requests|owner-notices/.test(path))).toEqual([]);
    for (const path of ["/ownership-requests", "/owner-notices"]) expect((await call(member, "GET", path)).status).toBe(403);
    expect((await call(member, "POST", "/owner-notices/seen", { ids: [] })).status).toBe(403);
    expect((await call(member, "POST", `/contacts/${contact.id}/ownership-requests`, { reason: null })).status).toBe(403);
  }
  // Their customers are removed as before.
  expect((await call(context, "DELETE", `/contacts/${contact.id}`)).status).toBe(200);
});
