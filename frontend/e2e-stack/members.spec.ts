import { emailLink } from "./stack";
import {
  button,
  call,
  confirmBothChannels,
  expect,
  fillSignUp,
  get,
  heading,
  newPerson,
  region,
  signUpOwner,
  test,
} from "./test";

test("an invited person signs up, joins, changes role and leaves", async ({ page, context, newContext }) => {
  const owner = await signUpOwner(context, "Ana");
  const bruno = newPerson("Bruno");

  await page.goto("/configuracoes/membros");
  await button(page, "Convidar pessoa").first().click();
  const invite = page.getByRole("dialog", { name: "Convidar pessoa" });
  await invite.getByLabel("E-mail").fill(bruno.email);
  await invite.getByRole("radio", { name: /^Corretor/ }).check();
  await invite.getByRole("button", { name: "Enviar convite" }).click();
  await expect(page.getByText(`Convite enviado para ${bruno.email}.`)).toBeVisible();
  const link = await emailLink(bruno.email, "Você recebeu um convite no Imobflix");

  const brunoContext = await newContext();
  const brunoPage = await brunoContext.newPage();
  const invitationTitle = `Convite para ${owner.account}`;

  await test.step("the invitation survives the sign-up", async () => {
    await brunoPage.goto(link);
    await expect(heading(brunoPage, invitationTitle)).toBeVisible();
    expect(brunoPage.url()).not.toContain("token");
    await brunoPage.getByRole("link", { name: "Fazer cadastro" }).click();
    await fillSignUp(brunoPage, bruno);
    await confirmBothChannels(brunoPage, bruno);
    await expect(brunoPage).toHaveURL("/convite");
    await expect(heading(brunoPage, invitationTitle)).toBeVisible();
    expect(await get(brunoContext, "/me")).toMatchObject({ workspace: null });
    await button(brunoPage, "Aceitar convite").click();
    await expect(brunoPage.getByText(`Agora você participa da conta ${owner.account}.`)).toBeVisible();
    // Início, and not the six steps of the profile, which can wait.
    await expect(brunoPage).toHaveURL("/");
    await expect(region(brunoPage, "Comece pelo primeiro cliente").getByRole("link", { name: "Complete seu perfil quando puder" })).toBeVisible();
  });

  await test.step("a broker sees the members, without e-mails, and manages nobody", async () => {
    await brunoPage.goto("/configuracoes/membros");
    await expect(brunoPage.getByText(owner.name).filter({ visible: true })).toBeVisible();
    await expect(brunoPage.getByText(owner.email)).toHaveCount(0);
    await expect(button(brunoPage, "Convidar pessoa")).toHaveCount(0);
    for (const path of ["/audit-records", "/invitations", "/subscription"]) {
      expect((await call(brunoContext, "GET", path)).status, path).toBe(403);
    }
    const invited = await call(brunoContext, "POST", "/invitations", { email: "outra@example.com", role: "assistant" });
    expect(invited.status).toBe(403);
  });

  const openBruno = async () => {
    await page.goto("/configuracoes/membros");
    await button(page, `Gerenciar ${bruno.name}`).click();
    return page.getByRole("dialog", { name: bruno.name });
  };

  await test.step("a new role is worth from the next request", async () => {
    const sheet = await openBruno();
    await sheet.getByRole("radio", { name: /^Administrador/ }).check();
    await sheet.getByRole("checkbox", { name: "Pode ver o financeiro" }).check();
    await sheet.getByRole("button", { name: "Salvar" }).click();
    await expect(page.getByText("Papel alterado.")).toBeVisible();
    const { workspace } = await get<{ workspace: { role: string; permissions: string[] } }>(brunoContext, "/me");
    expect(workspace.role).toBe("admin");
    expect(workspace.permissions).toContain("finance:access");
    expect((await call(brunoContext, "GET", "/audit-records")).status).toBe(200);
  });

  await test.step("the owner cannot be demoted or removed by an admin", async () => {
    const members = await get<{ id: string; role: string }[]>(brunoContext, "/members");
    const path = `/members/${members.find(({ role }) => role === "owner")?.id}`;
    expect((await call(brunoContext, "PATCH", path, { role: "assistant" })).status).toBe(403);
    expect((await call(brunoContext, "DELETE", path)).status).toBe(403);
  });

  await test.step("a removed member loses access at once, and the link is spent", async () => {
    const sheet = await openBruno();
    await sheet.getByRole("button", { name: "Remover da conta" }).click();
    await button(page, "Remover membro").click();
    await expect(page.getByText(`${bruno.name} não faz mais parte da conta.`)).toBeVisible();
    expect(await call(brunoContext, "GET", "/members")).toMatchObject({
      status: 403,
      body: { error: { code: "workspace_required" } },
    });
    await brunoPage.goto("about:blank");
    await brunoPage.goto(link);
    await expect(heading(brunoPage, "Este convite não vale mais")).toBeVisible();
  });
});
