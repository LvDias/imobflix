import type { BrowserContext } from "@playwright/test";
import { button, call, expect, get, heading, joinAccount, region, signUpAgency, test, type Schemas } from "./test";

type Failure = Schemas["ErrorBody"];

// The site has the departures off. `make e2e-stack-run E2E_DEPARTURES=false` runs only the files that end in `-off`.
test("with the departures off nobody leaves nor is removed, by the API or by the page", async ({ context, newContext }) => {
  const owner = await signUpAgency(context, "Ana");
  const broker = await newContext();
  const bruno = await joinAccount(context, broker, "Bruno", "broker");
  const members = () => get<Schemas["MemberDto"][]>(context, "/members?per_page=100");
  const before = await members();
  const brunoId = before.find(({ name }) => name === bruno.name)!.id;

  const start = async (who: BrowserContext, current_password: string, member_id: string | null) => {
    const { version } = await get<Schemas["DeparturePreviewDto"]>(who, `/departure-preview${member_id ? `?member_id=${member_id}` : ""}`);
    const { status, body } = await call<Failure>(who, "POST", "/member-departures/start", { version, current_password, member_id });
    return [status, body.error.code];
  };
  await test.step("the API refuses, and everybody stays", async () => {
    for (const who of [context, broker]) expect((await get<Schemas["CurrentUserDto"]>(who, "/me")).departures_enabled).toBe(false);
    expect(await start(broker, bruno.password, null)).toEqual([409, "refused"]);
    expect(await start(context, owner.password, brunoId)).toEqual([409, "refused"]);
    expect((await call(context, "DELETE", `/members/${brunoId}`)).status).toBe(409);
    expect(await members()).toEqual(before);
    expect(await get(broker, "/departures")).toEqual([]);
    expect(await get(context, "/member-departures")).toEqual([]);
  });

  await test.step("no page offers it, and the two addresses are not found", async () => {
    const [own, agency] = [await broker.newPage(), await context.newPage()];
    await own.goto("/configuracoes/membros");
    await expect(heading(own, "Membros")).toBeVisible();
    await expect(own.getByText(owner.name).first()).toBeVisible();
    await expect(region(own, "Sair da imobiliária")).toHaveCount(0);
    await agency.goto("/configuracoes/membros");
    await button(agency, new RegExp(`${bruno.name}`)).click();
    const sheet = agency.getByRole("dialog");
    await expect(sheet.getByText("Ainda não é possível remover pessoas de uma imobiliária.")).toBeVisible();
    await expect(sheet.getByText("Remover da imobiliária")).toHaveCount(0);
    await own.goto("/configuracoes/membros/sair");
    await agency.goto(`/configuracoes/membros/${brunoId}/remover`);
    for (const page of [own, agency]) await expect(heading(page, "Página não encontrada")).toBeVisible();
  });
});
