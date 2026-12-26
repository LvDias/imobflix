import { emailLink, takeMail } from "./stack";
import { openSecurityRow } from "../e2e/security-rows";
import { button, call, expect, heading, signIn, signUpOwner, test } from "./test";

test("the password is changed, then recovered by e-mail", async ({ page, context, newContext }) => {
  const ana = await signUpOwner(context, "Ana");
  const second = { ...ana, password: "Outra-senha-longa-2!" };
  const third = { ...ana, password: "Terceira-senha-longa-3!" };
  const phone = await newContext();
  expect((await call(phone, "POST", "/sign-in", ana)).status).toBe(200);

  await test.step("a change ends the other sessions and sends a notice", async () => {
    await page.goto("/configuracoes/seguranca");
    await openSecurityRow(page, "Senha");
    await button(page, "Alterar senha").click();
    await page.getByLabel("Senha atual").fill("senha errada");
    await page.getByLabel("Nova senha").fill(second.password);
    await button(page, "Alterar senha").click();
    await expect(page.getByText("Senha incorreta.")).toBeVisible();
    await page.getByLabel("Senha atual").fill(ana.password);
    await button(page, "Alterar senha").click();
    await expect(page.getByText("Senha alterada. As outras sessões foram encerradas.")).toBeVisible();
    expect((await call(context, "GET", "/me")).status).toBe(200);
    expect((await call(phone, "GET", "/me")).status).toBe(401);
    expect((await call(phone, "POST", "/sign-in", ana)).status).toBe(401);
    expect(await takeMail(ana.email, "Sua senha do Imobflix foi alterada")).toContain("/recuperar-senha");
  });

  const visitor = await (await newContext()).newPage();
  const link = await test.step("the recovery link arrives by e-mail", async () => {
    await visitor.goto("/recuperar-senha");
    await visitor.getByLabel("E-mail").fill(ana.email);
    await button(visitor, "Enviar link").click();
    await expect(heading(visitor, "Confira seu e-mail")).toBeVisible();
    return emailLink(ana.email, "Crie uma nova senha no Imobflix");
  });
  const reset = async () => {
    await visitor.goto("about:blank");
    await visitor.goto(link);
    await visitor.getByLabel("Nova senha").fill(third.password);
    expect(visitor.url()).not.toContain("token");
    await button(visitor, "Salvar nova senha").click();
  };

  await test.step("the reset ends every session, opens none and sends a notice", async () => {
    await reset();
    await expect(visitor.getByText("Senha alterada. Entre com a nova senha.")).toBeVisible();
    expect((await call(visitor.context(), "GET", "/me")).status).toBe(401);
    expect((await call(context, "GET", "/me")).status).toBe(401);
    await takeMail(ana.email, "Sua senha do Imobflix foi alterada");
  });

  await test.step("the link works once", async () => {
    await reset();
    await expect(heading(visitor, "Este link não vale mais")).toBeVisible();
  });

  await test.step("only the last password signs in", async () => {
    await signIn(visitor, second);
    await expect(visitor.getByText("E-mail ou senha incorretos.")).toBeVisible();
    await signIn(visitor, third);
    await expect(visitor).toHaveURL("/");
  });
});
