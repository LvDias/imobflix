import { expectAccessible } from "../e2e/axe";
import { openAll } from "../e2e/record-rows";
import { fill, october, place } from "./finance";
import { expect, signUpOwner, test } from "./test";

const screens: [path: string, loaded: string, search?: Record<string, string>][] = [
  ["", "Recebido em outubro de 2026"],
  ["/lancamentos", "Gasto da Ana"],
  ["/fluxo-de-caixa", "Outubro"],
  ["/cartoes", "Cartão da Ana"],
  ["/avisos", "Cobrança da Ana"],
  ["/metas", "Marketing"],
  ["/dividas", "Empréstimo da Ana"],
  ["/patrimonio", "Patrimônio líquido"],
  ["/importar", "Arquivo do extrato"],
  ["/conciliacao", "Retiradas da empresa"],
  ["/comissoes", "Casa Inventada"],
  ["/ajustes", "Pessoal da Ana", { secao: "livros" }],
];

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`the finance screens with real data have no axe violations at ${width} px, ${colorScheme}`, async ({ page, context }) => {
      test.setTimeout(180_000);
      await signUpOwner(context, "Ana");
      const { company, personal } = await fill(context);
      await page.setViewportSize({ width, height: 900 });
      await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      for (const [path, loaded, search] of screens) {
        await test.step(path || "/", async () => {
          await page.goto(place(path, path === "/patrimonio" ? personal : company, { ...october, ...search }));
          await expect(page.getByRole("main").getByText(loaded).filter({ visible: true }).first()).toBeVisible();
          if (!path) await openAll(page);
          await expect(page.locator("main [aria-busy=true]")).toHaveCount(0);
          await expect(page.getByRole("main")).not.toContainText(/Não foi possível|não encontrado|não permitido/);
          await expectAccessible(page, width);
        });
      }
    });
  }
}
