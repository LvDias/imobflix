import type { BrowserContext, Page } from "@playwright/test";
import { storeAgencyProperty } from "./stack";
import { openAll } from "../e2e/record-rows";
import { call, expect, get, heading, joinAccount, newPhone, region, send, signUpAgency, test, type Schemas } from "./test";

test.describe.configure({ timeout: 240_000 });
// A skipped case proves nothing, so a stack without one of them fails here.
test.beforeAll(() => {
  const off = ["DEPARTURES_ENABLED", "AGENCY_PROPERTIES_ENABLED"].filter((name) => process.env[name] !== "true");
  if (off.length > 0) throw new Error(`${off.join(" and ")} must be true here and in the stack, as \`make e2e-stack\` does`);
});

type Side = Schemas["PropertyBelongsToDto"];

const street = "Rua Inventada do Segredo";
const first = "Casa que muda de lado";
const second = "Casa com pedido aberto";

const captation = (page: Page) => region(page, "Captação");
const toAnswer = (page: Page) => page.getByRole("region", { name: /^Pedidos para responder/ });
const sideOf = async (by: BrowserContext, id: string) =>
  (await get<Schemas["PropertyDto"]>(by, `/properties/${id}`)).listing!.belongs_to;
const requests = async (by: BrowserContext, id: string, more = "") =>
  (await call<Schemas["PropertySideRequestListResponse"]>(by, "GET", `/properties/side-requests?property_id=${id}${more}`)).body;

async function open(page: Page, id: string, title: string) {
  await page.goto(`/imoveis/${id}`);
  await expect(heading(page, title)).toBeVisible();
  await openAll(page);
}

/** Presses the button of "Captação" and confirms what it asks. */
async function decide(page: Page, name: string | RegExp, says: string, confirm: string, done: string) {
  await captation(page).getByRole("button", { name }).click();
  const question = page.getByRole("alertdialog");
  await expect(question).toContainText(says);
  await question.getByRole("button", { name: confirm, exact: true }).click();
  await expect(page.getByText(done, { exact: true }).first()).toBeVisible();
  await expect(question).toBeHidden();
}

/** Who answers finds the request on the first page and goes from there. */
async function followFromHome(page: Page, link: string, title: string) {
  await page.goto("/");
  await expect(toAnswer(page)).toContainText(title);
  await toAnswer(page).getByRole("link", { name: link }).click();
  await expect(heading(page, title)).toBeVisible();
  await openAll(page);
  await expect(captation(page)).toContainText("Nada muda até você responder.");
}

test("a property changes side only when the other side accepts, and the request of who leaves goes away", async ({
  context,
  newContext,
}) => {
  const [bruno, caio] = [await newContext(), await newContext()];
  await signUpAgency(context, "Ana");
  const broker = await joinAccount(context, bruno, "Bruno", "broker");
  await joinAccount(context, caio, "Caio", "broker");
  const workspace = (await get<Schemas["CurrentUserDto"]>(context, "/me")).workspace!.id;
  const members = await get<Schemas["MemberDto"][]>(context, "/members?per_page=100");
  const captor = members.find(({ name }) => name === broker.name)!.id;
  // Only with owners that the captor brought may a property pass to the captor.
  const contact = await send<Schemas["ContactDto"]>(bruno, "POST", "/contacts", {
    name: "Olga Inventada",
    whatsapp: newPhone(),
    ownership: "me",
  });
  const store = (number: number, title: string) =>
    storeAgencyProperty(workspace, number, { belongs_to: "agency", captor, owner: contact.id, title, street, notes: "Anotação inventada" });
  const [house, left] = [store(1, first), store(2, second)];
  const [ofAna, ofBruno, ofCaio] = [await context.newPage(), await bruno.newPage(), await caio.newPage()];
  const toBroker = `IM-0001: passar o imóvel para ${broker.name}`;

  const askForIt = () =>
    decide(ofBruno, /^Pedir mudança/, "O imóvel passa a ser seu e vai com você se sair.", "Enviar pedido", "Pedido enviado.");

  await test.step("the captor asks, and nothing changes", async () => {
    await open(ofBruno, house, first);
    await askForIt();
    await expect(captation(ofBruno)).toContainText("Esperando a resposta de outro administrador ou do titular.");
    await expect(captation(ofBruno).getByRole("button", { name: "Aceitar" })).toHaveCount(0);
    expect(await sideOf(context, house)).toBe("agency");
    await ofBruno.goto("/");
    await expect(heading(ofBruno, "Início")).toBeVisible();
    expect((await requests(bruno, house, "&answerable=true")).meta.total).toBe(0);
    await expect(toAnswer(ofBruno)).toHaveCount(0);
  });

  await test.step("who sees only the overview is told of no request", async () => {
    await open(ofCaio, house, first);
    await expect(captation(ofCaio)).toContainText(broker.name);
    // The request would come after the page: the API already answered that there is none.
    expect((await requests(caio, house)).meta.total).toBe(0);
    await expect(ofCaio.getByRole("main")).not.toContainText("Pedido para passar o imóvel");
    // The row is open and has no action: its only button is the one that closes it.
    const buttons = captation(ofCaio).getByRole("button");
    await expect(buttons).toHaveCount(1);
    await expect(buttons).toHaveAccessibleName("Captação");
    await expect(buttons).toHaveAttribute("aria-expanded", "true");
    const { id } = (await requests(context, house)).data[0]!;
    for (const [path, body] of [
      ["", { belongs_to: "captor" satisfies Side }],
      [`/${id}/accept`, undefined],
      [`/${id}/refuse`, undefined],
      [`/${id}/cancel`, undefined],
    ] as const) {
      expect((await call(caio, "POST", `/properties/${house}/side-requests${path}`, body)).status, path).toBe(404);
    }
    await ofCaio.goto("/");
    await expect(heading(ofCaio, "Início")).toBeVisible();
    await expect(toAnswer(ofCaio)).toHaveCount(0);
  });

  await test.step("the owner of the agency finds it on the first page and refuses", async () => {
    await followFromHome(ofAna, toBroker, first);
    await expect(captation(ofAna)).toContainText(`${broker.name} pediu em`);
    await decide(ofAna, "Recusar", "O imóvel continua como está.", "Recusar pedido", "Pedido recusado.");
    await expect(captation(ofAna)).not.toContainText("Nada muda até você responder.");
    expect(await sideOf(context, house)).toBe("agency");
  });

  await test.step("asked again and accepted, it is of the captor, and the team stops seeing it", async () => {
    await open(ofBruno, house, first);
    await askForIt();
    await followFromHome(ofAna, toBroker, first);
    await decide(ofAna, "Aceitar", "A equipe deixa de ver.", "Aceitar pedido", "Pedido aceito.");
    await expect(captation(ofAna)).toContainText(`${broker.name}, como captador`);
    expect(await sideOf(context, house)).toBe("captor");
    for (const part of ["", "/overview"]) expect((await call(caio, "GET", `/properties/${house}${part}`)).status, part).toBe(404);
    await ofCaio.goto(`/imoveis/${house}`);
    await expect(heading(ofCaio, "Não encontramos este imóvel")).toBeVisible();
    await open(ofBruno, house, first);
    await expect(captation(ofBruno)).toContainText("Você, como captador");
    await expect(region(ofBruno, "Histórico")).toContainText("Mudou de quem é o imóvel");
  });

  await test.step("the other way, the agency asks and the captor accepts", async () => {
    await open(ofAna, house, first);
    await decide(ofAna, /^Pedir mudança/, "A equipe passa a ver o imóvel.", "Enviar pedido", "Pedido enviado.");
    await expect(captation(ofAna)).toContainText(`Esperando a resposta de ${broker.name}.`);
    expect(await sideOf(context, house)).toBe("captor");
    expect((await call(caio, "GET", `/properties/${house}/overview`)).status).toBe(404);
    await followFromHome(ofBruno, "IM-0001: passar o imóvel para a imobiliária", first);
    await decide(ofBruno, "Aceitar", "Você continua como captador.", "Aceitar pedido", "Pedido aceito.");
    await expect(captation(ofBruno)).toContainText("Imobiliária");
    expect(await sideOf(context, house)).toBe("agency");
    await open(ofCaio, house, first);
    await expect(ofCaio.getByRole("main")).not.toContainText(street);
  });

  await test.step("who asked leaves the account, and the open request goes away", async () => {
    await open(ofBruno, left, second);
    await askForIt();
    const { id } = (await requests(context, left, "&status=open")).data[0]!;
    await ofAna.goto("/");
    await expect(toAnswer(ofAna)).toContainText(second);
    const { version } = await get<Schemas["DeparturePreviewDto"]>(bruno, "/departure-preview");
    await send(bruno, "POST", "/member-departures/start", { version, current_password: broker.password });

    expect((await requests(context, left, "&status=open")).meta.total).toBe(0);
    expect((await requests(context, left)).data).toMatchObject([{ id, status: "cancelled" }]);
    const late = await call<Schemas["ErrorBody"]>(context, "POST", `/properties/${left}/side-requests/${id}/accept`);
    expect([late.status, late.body.error.message]).toEqual([409, "Este pedido não vale mais."]);
    expect(await sideOf(context, left)).toBe("agency");
    await open(ofAna, left, second);
    await expect(captation(ofAna)).toContainText("Ninguém");
    await expect(captation(ofAna)).not.toContainText("Pedido para passar o imóvel");
    // Nobody to give it to.
    await expect(captation(ofAna).getByRole("button", { name: /^Pedir mudança/ })).toHaveCount(0);
    await ofAna.goto("/");
    await expect(heading(ofAna, "Início")).toBeVisible();
    await expect(toAnswer(ofAna)).toHaveCount(0);
    expect((await call(bruno, "GET", `/properties/side-requests?property_id=${left}`)).status).toBe(403);
  });
});
