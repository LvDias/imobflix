import type { BrowserContext, Page } from "@playwright/test";
import { legalVersions } from "../lib/legal";
import { webUrl, withTerms } from "./stack";
import { button, expect, heading, joinAccount, newPhone, send, shownAccount, signUpOwner, test, type Schemas } from "./test";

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
