import { expectAccessible } from "../e2e/axe";
import { fill, october, place } from "./finance";
import { expect, signUpOwner, test } from "./test";

const screens = [
  "", "/lancamentos", "/fluxo-de-caixa", "/cartoes", "/avisos", "/metas", "/dividas", "/patrimonio", "/importar", "/conciliacao",
  "/comissoes", "/ajustes",
];

for (const width of [360, 1280]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`the finance screens with real data have no axe violations at ${width} px, ${colorScheme}`, async ({ page, context }) => {
      await signUpOwner(context, "Ana");
      const { company, personal } = await fill(context);
      await page.setViewportSize({ width, height: 900 });
      await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      for (const path of screens) {
        await test.step(path || "/", async () => {
          await page.goto(place(path, path === "/patrimonio" ? personal : company, october));
          await expect(page.getByRole("main").getByRole("heading", { level: 1 })).toBeVisible();
          await expect(page.locator("main [aria-busy=true]")).toHaveCount(0);
          await expect(page.getByRole("main")).not.toContainText(/Não foi possível|não encontrado|não permitido/);
          await expectAccessible(page, width);
        });
      }
    });
  }
}
