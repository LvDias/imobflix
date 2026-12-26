import { authenticator } from "./stack";
import { openSecurityRow } from "../e2e/security-rows";
import {
  button,
  confirmBothChannels,
  expect,
  fillSignUp,
  heading,
  newPerson,
  send,
  signIn,
  signUpOwner,
  test,
  type Schemas,
} from "./test";

test("sign-up, both codes, workspace, plan, profile step, two-step verification, sign-out and sign-in", async ({
  page,
  context,
}) => {
  const ana = newPerson("Ana");
  const answers: string[] = [];
  page.on("response", async (response) => {
    if (response.url().includes("/api/")) answers.push(await response.text().catch(() => ""));
  });

  await test.step("the session opens only after both codes", async () => {
    await page.goto("/cadastro");
    await fillSignUp(page, ana);
    expect((await context.request.get("/api/me")).status()).toBe(401);
    await confirmBothChannels(page, ana);
    await expect(page).toHaveURL("/criar-conta");

    const cookies = (await context.cookies()).filter(({ name }) => name.startsWith("__Host-"));
    expect(cookies.length).toBeGreaterThanOrEqual(2);
    for (const cookie of cookies) expect(cookie).toMatchObject({ httpOnly: true, secure: true, sameSite: "Lax" });
    const stored = await page.evaluate(() => JSON.stringify([{ ...localStorage }, { ...sessionStorage }, document.cookie]));
    for (const { value } of cookies) {
      expect(stored).not.toContain(value);
      expect(answers.join()).not.toContain(value);
    }
  });

  await test.step("the workspace starts on the free plan", async () => {
    await expect(page.getByLabel("Nome da conta")).toHaveValue(ana.name);
    await page.getByLabel("CPF", { exact: true }).fill(ana.cpf);
    await button(page, "Criar conta").click();
    await expect(page).toHaveURL("/");
    await expect(page.getByText("Conta criada.")).toBeVisible();
    await expect(page.getByRole("region", { name: "Comece pelo primeiro cliente" })).toBeVisible();
    await page.goto("/configuracoes/plano");
    const plan = page.getByText("Gratuito", { exact: true });
    const preparing = page.getByText("Estamos preparando seu plano.");
    await expect(plan.or(preparing)).toBeVisible();
    // The outbox delivers the new workspace to billing within a second or two.
    await expect(async () => {
      if (await preparing.isVisible()) await button(page, "Atualizar").click();
      await expect(plan).toBeVisible({ timeout: 1_000 });
    }).toPass({ timeout: 15_000 });
    await expect(page.getByText("Ainda não há uso neste mês.")).toBeVisible();
    await expect(page.getByRole("main")).not.toContainText("R$");
  });

  await test.step("a profile step is saved", async () => {
    await page.goto("/configuracoes/perfil?etapa=identificacao");
    await page.getByLabel("Nome profissional").fill("Ana Corretora");
    await button(page, "Salvar e continuar").click();
    await expect(heading(page, "Etapa 2 de 6: CRECI", 2)).toBeFocused();
    await page.goto("/configuracoes/perfil?etapa=identificacao");
    await expect(page.getByLabel("Nome profissional")).toHaveValue("Ana Corretora");
  });

  const { nextCode, recoveryCode } = await test.step("two-step verification is turned on", async () => {
    await page.goto("/configuracoes/seguranca");
    await openSecurityRow(page, "Verificação em duas etapas");
    await button(page, "Ativar").click();
    await page.getByLabel("Senha atual").fill("senha errada");
    await button(page, "Continuar").click();
    await expect(page.getByText("Senha incorreta.")).toBeVisible();
    await page.getByLabel("Senha atual").fill(ana.password);
    await button(page, "Continuar").click();
    await expect(page.getByRole("img", { name: "QR code para o aplicativo autenticador" })).toBeVisible();
    const key = await page.getByText(/^([A-Z2-7]{4} ?){8}$/).innerText();
    const nextCode = authenticator(key.replaceAll(" ", ""));
    await button(page, "Continuar").click();
    await page.getByLabel("Código do aplicativo").fill(await nextCode());
    await button(page, "Ativar verificação").click();
    await expect(heading(page, /^Etapa 4/, 3)).toBeFocused();
    const codes = await page.locator("form").getByRole("listitem").allInnerTexts();
    expect(new Set(codes).size).toBe(10);
    await page.getByRole("checkbox", { name: /^Guardei os códigos/ }).check();
    await button(page, "Concluir").click();
    await expect(page.getByText("Restam 10 de 10 códigos de recuperação")).toBeVisible();
    return { nextCode, recoveryCode: codes[0] };
  });

  const signOut = async () => {
    await page.goto("/configuracoes/seguranca");
    await openSecurityRow(page, "Aparelhos conectados");
    await button(page, "Sair").click();
    await expect(page).toHaveURL("/entrar");
    expect((await context.request.get("/api/me")).status()).toBe(401);
  };

  await test.step("signing in asks for the app code", async () => {
    await signOut();
    await signIn(page, ana);
    await expect(page).toHaveURL("/entrar/verificacao");
    expect((await context.request.get("/api/me")).status()).toBe(401);
    await page.getByLabel("Código do aplicativo").fill(await nextCode());
    await button(page, "Confirmar").click();
    await expect(page).toHaveURL("/");
    expect((await context.request.get("/api/me")).status()).toBe(200);
  });

  await test.step("a recovery code signs in once", async () => {
    await signOut();
    const useRecoveryCode = async () => {
      await signIn(page, ana);
      await expect(page).toHaveURL("/entrar/verificacao");
      await button(page, "Usar um código de recuperação").click();
      await page.getByLabel("Código de recuperação").fill(recoveryCode);
      await button(page, "Confirmar").click();
    };
    await useRecoveryCode();
    await expect(page.getByText("Você usou um código de recuperação. Restam 9.")).toBeVisible();
    await signOut();
    await useRecoveryCode();
    await expect(page.getByText("Código incorreto ou já usado.")).toBeVisible();
  });
});

test("two-step verification is turned off with the password and a code", async ({ page, context }) => {
  const ana = await signUpOwner(context, "Ana");
  const { secret } = await send<Schemas["TwoFactorSetupDto"]>(context, "POST", "/two-factor", {
    current_password: ana.password,
  });
  const nextCode = authenticator(secret);
  await send(context, "POST", "/two-factor/confirm", { code: await nextCode() });

  await page.goto("/configuracoes/seguranca");
  await openSecurityRow(page, "Verificação em duas etapas");
  await button(page, "Desativar").click();
  await page.getByLabel("Senha atual").fill(ana.password);
  await page.getByLabel("Código do aplicativo").fill(await nextCode());
  await button(page, "Desativar verificação").click();
  await expect(page.getByText("Verificação em duas etapas desativada.")).toBeVisible();
  await openSecurityRow(page, "Aparelhos conectados");
  await button(page, "Sair").click();
  await expect(page).toHaveURL("/entrar");
  await signIn(page, ana);
  await expect(page).toHaveURL("/");
});
