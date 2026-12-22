import { authenticator } from "./stack";
import {
  button,
  call,
  confirmBothChannels,
  expect,
  fillSignUp,
  get,
  heading,
  newPerson,
  send,
  signIn,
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
    await expect(page).toHaveURL("/configuracoes/perfil?etapa=identificacao");
    await expect(page.getByText("Conta criada. Agora complete seu perfil.")).toBeVisible();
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
    expect((await call(context, "POST", "/two-factor", { current_password: "senha errada" })).status).toBe(422);
    const { secret } = await send<Schemas["TwoFactorSetupDto"]>(context, "POST", "/two-factor", {
      current_password: ana.password,
    });
    expect(await get(context, "/two-factor")).toEqual({ enabled: false, recovery_codes_left: 0 });
    const nextCode = authenticator(secret);
    const { recovery_codes: codes } = await send<Schemas["RecoveryCodesDto"]>(context, "POST", "/two-factor/confirm", {
      code: await nextCode(),
    });
    expect(new Set(codes).size).toBe(10);
    expect(await get(context, "/two-factor")).toEqual({ enabled: true, recovery_codes_left: 10 });
    return { nextCode, recoveryCode: codes[0] };
  });

  const signOut = async () => {
    await page.goto("/configuracoes");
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
