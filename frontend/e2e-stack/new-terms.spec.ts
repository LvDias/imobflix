import type { BrowserContext, Page } from "@playwright/test";
import { legalVersions } from "../lib/legal";
import { newCpf, routinesUntil, webUrl, withTerms } from "./stack";
import {
  button,
  expect,
  get,
  heading,
  joinAccount,
  newPhone,
  region,
  send,
  shownAccount,
  signUpAgency,
  signUpOwner,
  test,
  type Schemas,
} from "./test";

const version = "99.0";
const change = "Uma mudança inventada.";
const latest = `{number:"${legalVersions[0].number}",effectiveOn:`;

/** The API with the new terms answers this browser, and the list of the site has them: only the files it receives change. */
async function publishTerms(context: BrowserContext, apiUrl: string) {
  await context.route(`${webUrl}/api/**`, async (route) => {
    const response = await route.fetch({ url: route.request().url().replace(`${webUrl}/api`, apiUrl) });
    await route.fulfill({ response });
  });
  await context.route(`${webUrl}/_next/static/**/*.js*`, async (route) => {
    const response = await route.fetch();
    const code = await response.text();
    if (!code.includes(`[${latest}`)) return route.fulfill({ response });
    const added = `[{number:"${version}",effectiveOn:"2026-12-22",changes:["${change}"]},${latest}`;
    await route.fulfill({ contentType: "text/javascript; charset=utf-8", body: code.replaceAll(`[${latest}`, () => added) });
  });
}

async function accept(page: Page) {
  await expect(page.getByText("Valem desde 22/12/2026.")).toBeVisible();
  await expect(page.getByText(change)).toBeVisible();
  await page.getByRole("checkbox", { name: /^Li e aceito/ }).check();
  await button(page, "Aceitar e continuar").click();
  await expect(page.getByText("Aceite registrado.")).toBeVisible();
}

test("new terms close the account of each person until that person accepts, and nothing is lost", async ({
  page,
  context,
  newContext,
}) => {
  await signUpOwner(context, "Ana");
  const other = await newContext();
  await joinAccount(context, other, "Bruno", "broker");
  const customer = await send<Schemas["ContactDto"]>(context, "POST", "/contacts", {
    name: "Rui Inventado",
    whatsapp: newPhone(),
  });

  await withTerms(`${version}@2026-12-22`, async (apiUrl) => {
    const register = async (by: BrowserContext, name: string) => {
      const response = await by.request.post(`${apiUrl}/contacts`, {
        headers: { Origin: webUrl, ...(await shownAccount(by)) },
        data: { name, whatsapp: newPhone() },
      });
      return [response.status(), (await response.json()).error?.code];
    };
    const refused = [403, "terms_outdated"];
    await publishTerms(context, apiUrl);
    await publishTerms(other, apiUrl);
    const pageOfOther = await other.newPage();

    await test.step("who did not accept opens only the terms and Segurança", async () => {
      expect(await register(context, "Antes do aceite")).toEqual(refused);
      for (const path of ["/clientes", "/configuracoes/membros"]) {
        await page.goto(path);
        await expect(page).toHaveURL(`/novos-termos?voltar=${encodeURIComponent(path)}`);
      }
      await page.goto("/configuracoes/seguranca");
      await expect(heading(page, "Segurança")).toBeVisible();
      await expect(page.getByText("Uma versão nova espera o seu aceite.")).toBeVisible();
      await expect(page).toHaveURL("/configuracoes/seguranca");
    });

    await test.step("who accepts goes back to the page they wanted, with everything there", async () => {
      const path = `/clientes/${customer.id}`;
      await page.goto(path);
      await expect(page).toHaveURL(`/novos-termos?voltar=${encodeURIComponent(path)}`);
      await accept(page);
      await expect(page).toHaveURL(path);
      await expect(heading(page, customer.name)).toBeVisible();
      expect(await register(context, "Depois do aceite")).toEqual([201, undefined]);
    });

    await test.step("the other person of the account still has to accept", async () => {
      expect(await register(other, "Pela outra pessoa")).toEqual(refused);
      await pageOfOther.goto("/clientes");
      await expect(pageOfOther).toHaveURL("/novos-termos?voltar=%2Fclientes");
      await accept(pageOfOther);
      await expect(pageOfOther).toHaveURL("/clientes");
      await expect(heading(pageOfOther, "Clientes")).toBeVisible();
      expect(await register(other, "Pela outra pessoa")).toEqual([201, undefined]);
    });

    // A page still reading when this API goes away would fail the test.
    for (const each of [context, other]) await each.unrouteAll({ behavior: "ignoreErrors" });
  });
});

test("who did not accept contests in the account that asks, and nothing else opens there", async ({ context, newContext }) => {
  const ana = await signUpAgency(context, "Ana");
  const broker = await newContext();
  await joinAccount(context, broker, "Bruno", "broker");
  const customer = await send<Schemas["ContactDto"]>(broker, "POST", "/contacts", {
    name: "Rui Inventado",
    whatsapp: newPhone(),
    ownership: "me",
  });
  const asked = await context.request.post(`${webUrl}/api/contacts/${customer.id}/erasure-requests`, {
    headers: { Origin: webUrl, ...(await shownAccount(context)) },
    multipart: { reason: "A pessoa pediu", current_password: ana.password },
  });
  expect(asked.status(), await asked.text()).toBe(201);
  const activeAccount = async () => (await get<Schemas["CurrentUserDto"]>(broker, "/me")).workspace?.id;
  const agency = await activeAccount();
  const own = await send<Schemas["WorkspaceDto"]>(broker, "POST", "/workspaces", {
    name: "Conta do Bruno",
    document_type: "cpf",
    document: newCpf(),
  });
  await send(broker, "PUT", "/active-workspace", { workspace_id: own.id });
  expect(await activeAccount()).toBe(own.id);
  const request = async () => {
    const [found] = await get<Schemas["ErasureDto"][]>(context, `/erasure-requests?contact_id=${customer.id}`);
    return found!;
  };

  await withTerms(`${version}@2026-12-22`, async (apiUrl) => {
    await publishTerms(broker, apiUrl);
    const [page, otherTab] = [await broker.newPage(), await broker.newPage()];
    const contest = button(page, "Contestar: os dados de Rui Inventado");
    const sheet = page.getByRole("dialog", { name: "Contestar o pedido" });
    const moves = page.getByText(`Para contestar, você passa para a conta ${ana.account}.`);

    await test.step("the terms lead to what the other account asks, and to no record", async () => {
      await otherTab.goto("/configuracoes/seguranca");
      await expect(heading(otherTab, "Segurança")).toBeVisible();
      await page.goto("/");
      await expect(page).toHaveURL("/novos-termos");
      await page.getByRole("link", { name: "Ver pedidos" }).click();
      await expect(heading(page, "Pedidos de clientes")).toBeVisible();
      await expect(page.getByText("Motivo do pedido: A pessoa pediu")).toBeVisible();
      await expect(moves).toBeVisible();
      await expect(page.locator(`a[href*="${customer.id}"]`)).toHaveCount(0);
      expect(await activeAccount()).toBe(own.id);
    });

    await test.step("the account changes first, and the sheet of the same request opens by itself", async () => {
      await contest.click();
      await expect(sheet).toBeVisible();
      await expect(page).toHaveURL("/novos-termos/pedidos");
      expect(await activeAccount()).toBe(agency);
      // The change alone answers nothing.
      expect((await request()).contested_at ?? null).toBeNull();
      await expect.poll(() => sheet.evaluate((element) => element.contains(document.activeElement))).toBe(true);
      await page.keyboard.press("Escape");
      await expect(sheet).toBeHidden();
      await expect(heading(page, "Pedido para apagar os dados de Rui Inventado", 3)).toBeFocused();
      await expect(moves).toHaveCount(0);
      // Of the account that is no longer the active one.
      await expect(otherTab).toHaveURL("/novos-termos");
    });

    await test.step("in the right account, the sheet opens at once and the contest is recorded", async () => {
      await contest.press("Enter");
      await sheet.getByLabel("Motivo da contestação").fill("Ainda atendo");
      await sheet.getByRole("button", { name: "Enviar contestação" }).click();
      await expect(page.getByText("Contestação enviada.")).toBeVisible();
      await expect(page.getByText("Nenhum pedido espera a sua resposta.")).toBeVisible();
      await expect(heading(page, "Pedidos de clientes")).toBeFocused();
      const answered = await request();
      expect(answered.contested_at).toBeTruthy();
      expect(answered.contest_reason).toBe("Ainda atendo");
    });

    await test.step("the account stays closed until the acceptance, and then the customer is there", async () => {
      await page.goto(`/clientes/${customer.id}`);
      await expect(page).toHaveURL(`/novos-termos?voltar=${encodeURIComponent(`/clientes/${customer.id}`)}`);
      await expect(button(page, "Aceitar e continuar")).toBeVisible();
      await expect(page.getByRole("link", { name: "Ver pedidos" })).toHaveCount(0);
      await accept(page);
      await expect(page).toHaveURL(`/clientes/${customer.id}`);
      await expect(heading(page, "Rui Inventado")).toBeVisible();
    });

    await broker.unrouteAll({ behavior: "ignoreErrors" });
  });
});

test("who left answers for one item before accepting, and the rest stays closed", async ({ context, newContext }) => {
  // The customer arrives by the routines, which may have to start more than once.
  test.setTimeout(240_000);
  const ana = await signUpAgency(context, "Ana");
  const broker = await newContext();
  const bruno = await joinAccount(context, broker, "Bruno", "broker");
  const customer = await send<Schemas["ContactDto"]>(broker, "POST", "/contacts", {
    name: "Rui Inventado",
    whatsapp: newPhone(),
    ownership: "me",
    profession: "Profissão Inventada",
  });
  const asked = await context.request.post(`${webUrl}/api/contacts/${customer.id}/erasure-requests`, {
    headers: { Origin: webUrl, ...(await shownAccount(context)) },
    multipart: { reason: "A pessoa pediu", current_password: ana.password, block: "profession" },
  });
  expect(asked.status(), await asked.text()).toBe(201);
  const { version: seen } = await get<Schemas["DeparturePreviewDto"]>(broker, "/departure-preview");
  const { id: departure } = await send<{ id: string }>(broker, "POST", "/member-departures/start", {
    version: seen,
    current_password: bruno.password,
  });
  await send(broker, "POST", "/workspaces", { name: bruno.account, document_type: "cpf", document: bruno.cpf });
  const customers = () => get<Schemas["ContactDto"][]>(broker, "/contacts?per_page=100");
  await routinesUntil(async () => (await customers()).length === 1);
  const [{ id }] = await customers();
  const record = () => get<Schemas["ContactDto"]>(broker, `/contacts/${id}`);
  // What the person says that they did, in their own record.
  await send(broker, "PATCH", `/contacts/${id}`, { version: (await record()).version, profession: null });
  const before = await record();
  expect(before.profession ?? null).toBeNull();
  const requests = () => get<Schemas["CustomerRequestDto"][]>(broker, `/departures/${departure}/requests`);
  expect(await requests()).toMatchObject([{ block: "profession", has_arrived: true }]);

  await withTerms(`${version}@2026-12-22`, async (apiUrl) => {
    await publishTerms(broker, apiUrl);
    const page = await broker.newPage();
    const isClosed = async () => {
      for (const path of ["/departures", `/departures/${departure}`, `/contacts/${id}`]) {
        const response = await broker.request.get(`${apiUrl}${path}`, { headers: await shownAccount(broker) });
        expect([response.status(), (await response.json()).error?.code], path).toEqual([403, "terms_outdated"]);
      }
      await page.goto(`/clientes/${id}`);
      await expect(page).toHaveURL(`/novos-termos?voltar=${encodeURIComponent(`/clientes/${id}`)}`);
    };

    await test.step("the terms lead to the request, which says that the answer erases nothing", async () => {
      await isClosed();
      await page.getByRole("link", { name: "Ver pedidos" }).click();
      await expect(heading(page, "Pedidos de clientes")).toBeVisible();
      await expect(heading(page, /^Pedido para apagar profissão de Rui/, 3)).toBeVisible();
      await expect(page.getByText(`Você saiu de ${ana.account}.`)).toBeVisible();
      await expect(page.getByText("“Já apaguei” só registra a resposta.")).toBeVisible();
      await expect(page.locator(`a[href*="${id}"]:not([href^="/novos-termos"])`)).toHaveCount(0);
    });

    await test.step("the answer needs the password, and takes the request out of the list", async () => {
      await button(page, /^Já apaguei: profissão de Rui/).click();
      const sheet = page.getByRole("dialog");
      await sheet.getByLabel("Senha atual", { exact: true }).fill(bruno.password);
      await sheet.getByRole("button", { name: "Já apaguei" }).click();
      await expect(page.getByText("Resposta enviada.")).toBeVisible();
      await expect(page.getByText("Nenhum pedido espera a sua resposta.")).toBeVisible();
      await expect(heading(page, "Pedidos de clientes")).toBeFocused();
      expect(await requests()).toMatchObject([{ answer: "done" }]);
      // The answer alone changes nothing in the record.
      expect(await record()).toMatchObject({ version: before.version, name: before.name, whatsapp: before.whatsapp });
    });

    await test.step("everything else opens only after the acceptance, with the customer and the answer there", async () => {
      await isClosed();
      await expect(button(page, "Aceitar e continuar")).toBeVisible();
      await expect(page.getByRole("link", { name: "Ver pedidos" })).toHaveCount(0);
      await accept(page);
      await expect(page).toHaveURL(`/clientes/${id}`);
      await expect(heading(page, "Rui Inventado")).toBeVisible();
      await page.goto(`/configuracoes/seguranca/saidas/${departure}`);
      await expect(page.getByText(/^Você respondeu em .+ que já apagou\.$/)).toBeVisible();
    });

    await broker.unrouteAll({ behavior: "ignoreErrors" });
  });
});

test("who does not accept leaves the agency with the password, and nothing else opens", async ({ context, newContext }) => {
  const ana = await signUpAgency(context, "Ana");
  const [broker, colleague] = [await newContext(), await newContext()];
  const bruno = await joinAccount(context, broker, "Bruno", "broker");
  const caio = await joinAccount(context, colleague, "Caio", "broker");
  const customer = await send<Schemas["ContactDto"]>(broker, "POST", "/contacts", {
    name: "Rui Inventado",
    whatsapp: newPhone(),
    ownership: "me",
  });
  const members = () => get<Schemas["MemberDto"][]>(context, "/members?per_page=100");
  const memberId = async (name: string) => (await members()).find((member) => member.name === name)!.id;
  const [brunoId, caioId] = [await memberId(bruno.name), await memberId(caio.name)];

  await withTerms(`${version}@2026-12-22`, async (apiUrl) => {
    const closed = [403, "terms_outdated"];
    const answered = async (by: BrowserContext, path: string, data?: object) => {
      const headers = { Origin: webUrl, ...(await shownAccount(by)) };
      const url = `${apiUrl}${path}`;
      const response = await (data ? by.request.post(url, { headers, data }) : by.request.get(url, { headers }));
      return [response.status(), (await response.json()).error?.code];
    };

    await test.step("removing somebody waits for the acceptance", async () => {
      expect(await answered(context, `/departure-preview?member_id=${caioId}`)).toEqual(closed);
      expect(await answered(broker, `/departure-preview?member_id=${brunoId}`)).toEqual(closed);
      const removes = { member_id: caioId, version: "qualquer", current_password: ana.password };
      expect(await answered(context, "/member-departures/start", removes)).toEqual(closed);
    });

    await publishTerms(broker, apiUrl);
    const page = await broker.newPage();
    await test.step("the terms lead to the departure, which shows what goes", async () => {
      await page.goto("/");
      await expect(page).toHaveURL("/novos-termos");
      await button(page, `Ver a saída de ${ana.account}`).click();
      await expect(page).toHaveURL("/novos-termos/sair");
      await expect(heading(page, `Sair de ${ana.account}`)).toBeVisible();
      const goes = region(page, "Clientes que vão com você");
      await goes.getByRole("button", { expanded: false }).click();
      await expect(goes.getByRole("heading", { name: customer.name })).toBeVisible();
      for (const path of ["/contacts", `/contacts/${customer.id}`, "/members"]) {
        expect(await answered(broker, path), path).toEqual(closed);
      }
    });

    await test.step("the password ends the membership, and the terms still wait", async () => {
      await button(page, "Sair da imobiliária").click();
      const sheet = page.getByRole("dialog", { name: `Sair de ${ana.account}?` });
      await sheet.getByLabel("Senha atual", { exact: true }).fill(bruno.password);
      await sheet.getByRole("button", { name: "Sair da imobiliária" }).click();
      await expect(page.getByText(`Você saiu de ${ana.account}. Para ver a sua saída, aceite os novos Termos.`)).toBeVisible();
      await expect(button(page, "Aceitar e continuar")).toBeVisible();
      await expect(button(page, /^Ver a saída de/)).toHaveCount(0);
      expect((await members()).map(({ id }) => id)).not.toContain(brunoId);
      expect((await members()).map(({ id }) => id)).toContain(caioId);
      expect(await answered(broker, "/departures")).toEqual(closed);
    });

    await test.step("accepting opens the page of the departure", async () => {
      await accept(page);
      await expect(page).toHaveURL(/\/configuracoes\/seguranca\/saidas\/[0-9a-f-]+$/);
    });

    await broker.unrouteAll({ behavior: "ignoreErrors" });
  });
});
