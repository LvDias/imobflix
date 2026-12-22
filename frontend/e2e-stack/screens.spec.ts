import { expectAccessible } from "../e2e/axe";
import { call, expect, heading, newPerson, signUpOwner, test } from "./test";

test("screens with real data have no axe violations at 360 px and 1280 px", async ({ page, context }) => {
  await signUpOwner(context, "Ana");
  await call(context, "POST", "/invitations", { email: newPerson("Convidada").email, role: "assistant" });
  await page.emulateMedia({ reducedMotion: "reduce" });
  for (const width of [360, 1280]) {
    await page.setViewportSize({ width, height: 800 });
    for (const [path, title, loaded] of [
      ["perfil", "Perfil", "Etapa 1 de 6"],
      ["membros", "Membros", "Convites pendentes"],
      ["plano", "Plano e uso", "Gratuito"],
      ["seguranca", "Segurança", "Em uso agora"],
      ["auditoria", "Auditoria", "workspace"],
    ]) {
      await test.step(`${path} at ${width} px`, async () => {
        await page.goto(`/configuracoes/${path}`);
        await expect(heading(page, title)).toBeVisible();
        await expect(page.getByText(loaded).filter({ visible: true }).first()).toBeVisible();
        await expectAccessible(page, width);
      });
    }
  }
});
