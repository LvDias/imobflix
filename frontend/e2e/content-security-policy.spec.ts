import type { Page } from "@playwright/test";
import { expect, test } from "./test";

const nonceOf = (policy = "") => /'nonce-([^']+)'/.exec(policy)?.[1] ?? "";

async function watchRefused(page: Page) {
  const refused: string[] = [];
  await page.exposeFunction("reportRefused", (violation: string) => refused.push(violation));
  await page.addInitScript(() => {
    document.addEventListener("securitypolicyviolation", ({ effectiveDirective, blockedURI }) => {
      (window as unknown as { reportRefused: (violation: string) => void }).reportRefused(`${effectiveDirective} ${blockedURI}`);
    });
  });
  return refused;
}

for (const path of ["/", "/termos", "/componentes", "/nao-existe"]) {
  test(`${path} runs only scripts with the nonce of its own request`, async ({ page, request }) => {
    const answer = await request.get(path);
    const policy = answer.headers()["content-security-policy"] ?? "";
    const nonce = nonceOf(policy);
    expect(nonce).not.toBe("");
    expect(/script-src [^;]*/.exec(policy)?.[0]).not.toContain("unsafe-inline");
    const scripts = (await answer.text()).match(/<script[^>]*>/g) ?? [];
    expect(scripts.length).toBeGreaterThan(0);
    expect(scripts.filter((script) => !script.includes(`nonce="${nonce}"`))).toEqual([]);

    const refused = await watchRefused(page);
    const visit = await page.goto(path);
    const visitNonce = nonceOf(visit?.headers()["content-security-policy"]);
    expect(visitNonce).not.toBe("");
    expect(visitNonce).not.toBe(nonce);
    await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
    expect(refused).toEqual([]);

    await page.evaluate(() => {
      const image = document.createElement("div");
      image.innerHTML = `<img src="data:," onerror="document.title = 'injected'">`;
      document.body.append(image);
    });
    await expect.poll(() => refused.length).toBeGreaterThan(0);
    await expect(page).not.toHaveTitle("injected");
    await expect(page.locator("html")).toHaveClass(/light|dark/);
  });
}

for (const path of ["/entrar", "/recuperar-senha", "/redefinir-senha", "/cadastro", "/cadastro/verificacao", "/criar-conta", "/configuracoes/perfil", "/configuracoes/seguranca", "/configuracoes/seguranca/atividade", "/configuracoes/seguranca/regras-aceitas", "/configuracoes/membros", "/configuracoes/funil", "/configuracoes/formularios", "/configuracoes/modelos", "/agenda", "/clientes", "/clientes/0193e0a0-0000-7000-8000-0000000000b1", "/negocios", "/negocios/0193e0a0-0000-7000-8000-0000000000d1", "/financeiro", "/financeiro/fluxo-de-caixa", "/financeiro/cartoes", "/financeiro/lancamentos?novo=1", "/financeiro/importar", "/financeiro/comissoes", "/financeiro/taxas-de-aluguel", "/financeiro/avisos", "/financeiro/metas", "/financeiro/dividas", "/financeiro/patrimonio", "/financeiro/conciliacao", "/financeiro/componentes", "/financeiro/ajustes?secao=categorias"]) {
  test(`${path} loads without a refused script`, async ({ page }) => {
    const refused = await watchRefused(page);
    if (path === "/entrar") await page.route("**/api/**", (route) => route.fulfill({ status: 401, json: {} }));
    await page.goto(path);
    await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
    await page.waitForLoadState("networkidle");
    expect(refused).toEqual([]);
  });
}
