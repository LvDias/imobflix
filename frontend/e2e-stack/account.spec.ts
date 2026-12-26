import { marketingConsentVersion } from "../lib/legal";
import { countMail, emailCode, takeMail, whatsAppCode } from "./stack";
import { openSecurityRow } from "../e2e/security-rows";
import { button, call, expect, get, newPerson, signIn, signUpOwner, test } from "./test";

test("the e-mail changes only with the code, and the old address is told", async ({ page, context, newContext }) => {
  const ana = await signUpOwner(context, "Ana");
  const { email } = newPerson("Nova");
  const notice = "O e-mail do seu acesso ao Imobflix mudou";

  await page.goto("/configuracoes/seguranca");
  await openSecurityRow(page, "E-mail e celular");
  await button(page, "Alterar e-mail").click();
  await page.getByLabel("Novo e-mail").fill(email);
  await page.getByLabel("Senha atual").fill("senha errada");
  await button(page, "Enviar código").click();
  await expect(page.getByText("Senha incorreta.")).toBeVisible();
  await page.getByLabel("Senha atual").fill(ana.password);
  await button(page, "Enviar código").click();
  const code = await emailCode(email);
  const other = await newContext();
  expect((await call(other, "POST", "/sign-in", { email, password: ana.password })).status).toBe(401);
  expect(await countMail(ana.email, notice)).toBe(0);

  await page.getByLabel("Código do e-mail").fill(code);
  await button(page, "Confirmar").click();
  await expect(page.getByText("E-mail alterado.")).toBeVisible();
  expect(await takeMail(ana.email, notice)).not.toContain(email);
  expect(await countMail(email, notice)).toBe(0);
  expect((await call(other, "POST", "/sign-in", ana)).status).toBe(401);
  expect((await call(other, "POST", "/sign-in", { email, password: ana.password })).status).toBe(200);
});

test("sessions end one by one or all at once, on the next request", async ({ page, context, newContext }) => {
  const ana = await signUpOwner(context, "Ana");
  const other = await newContext();
  const otherPage = await other.newPage();
  const signedIn = async () => (await call(other, "GET", "/me")).status === 200;
  await signIn(otherPage, ana);
  await expect(otherPage).toHaveURL("/");

  await page.goto("/configuracoes/seguranca");
  await openSecurityRow(page, "Aparelhos conectados");
  await expect(page.getByText("Este aparelho", { exact: true })).toHaveCount(1);
  await button(page, /^Encerrar sessão: /).click();
  await expect(page.getByText("Sessão encerrada.")).toBeVisible();
  await expect(page.getByText("Nenhum outro aparelho conectado.")).toBeVisible();
  expect(await signedIn()).toBe(false);

  await otherPage.goto("/entrar");
  await signIn(otherPage, ana);
  await expect(otherPage).toHaveURL("/");
  await button(page, "Encerrar todas as sessões").click();
  await button(page, "Encerrar todas").click();
  await expect(page).toHaveURL("/entrar?aviso=sessoes-encerradas");
  await expect(page.getByText("Todas as sessões foram encerradas.")).toBeVisible();
  expect((await call(context, "GET", "/me")).status).toBe(401);
  expect(await signedIn()).toBe(false);
  expect((await call(other, "POST", "/sessions/refresh")).status).toBe(401);
  await otherPage.goto("/configuracoes/perfil");
  await expect(otherPage).toHaveURL(/^http:\/\/localhost:\d+\/entrar\?/);
});

test("the phone changes only with the WhatsApp code, and the e-mail is told", async ({ page, context }) => {
  const ana = await signUpOwner(context, "Ana");
  const { phone } = newPerson("Nova");
  const savedPhone = async () => (await get<{ phone: string }>(context, "/me")).phone;
  await page.goto("/configuracoes/seguranca");
  await openSecurityRow(page, "E-mail e celular");
  await button(page, "Alterar celular").click();
  await page.getByLabel("Novo celular com DDD").fill(phone);
  await page.getByLabel("Senha atual").fill(ana.password);
  await button(page, "Enviar código").click();
  await expect(page.getByLabel("Código do celular")).toBeVisible();
  const code = await whatsAppCode(phone);
  expect(await savedPhone()).toContain(ana.phone);

  await page.getByLabel("Código do celular").fill(code);
  await button(page, "Confirmar").click();
  await expect(page.getByText("Celular alterado.")).toBeVisible();
  expect(await savedPhone()).toContain(phone);
  expect(await takeMail(ana.email, "O celular do seu acesso ao Imobflix mudou")).not.toContain(phone);
});

test("the marketing consent starts refused, and is given and withdrawn at any time", async ({ page, context }) => {
  await signUpOwner(context, "Ana");
  const outdated = await call(context, "PUT", "/marketing-consent", { granted: true, version: "0.0" });
  expect(outdated.status).toBe(422);
  const consent = page.getByRole("checkbox", { name: /^Quero receber novidades/ });

  await page.goto("/configuracoes/seguranca");
  await expect(consent).not.toBeChecked();
  await consent.click();
  await expect(page.getByText("Autorização registrada.")).toBeVisible();
  await page.reload();
  await expect(consent).toBeChecked();
  await expect(page.getByText(/^Autorizado em /)).toBeVisible();
  expect(await get(context, "/marketing-consent")).toMatchObject({ granted: true, version: marketingConsentVersion });

  await consent.click();
  await expect(page.getByText("Autorização retirada.")).toBeVisible();
  await page.reload();
  await expect(consent).not.toBeChecked();
});
