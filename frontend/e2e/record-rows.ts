import { expect, type BrowserContext, type Page } from "@playwright/test";

// The blocks of a property start as closed rows. A page that the person comes back to may have them open already.
export async function openAll(page: Page) {
  const button = page.getByRole("button", { name: /^(Abrir|Fechar) tudo$/ });
  await expect(button).toBeVisible();
  // Only now: before the record shows its rows there is no notice to wait for. Past one second, or after a reading that failed,
  // the notices may still come and push this button down.
  await expect(page.getByRole("button", { name: "Enviar no WhatsApp" })).toHaveCount(0);
  if ((await button.textContent()) === "Abrir tudo") await button.click();
  await expect(button).toHaveText("Fechar tudo");
}

// For the scenes of the record of a customer, of a deal or of a development that are about something else: opens its rows as soon as each page shows them.
export async function openRecordRows(context: BrowserContext) {
  await context.addInitScript(() => {
    const opened = new WeakSet<Element>();
    new MutationObserver(() => {
      if (!/^\/(clientes|negocios|imoveis\/empreendimentos)\/[^/]+$/.test(window.location.pathname)) return;
      // The history of a deal starts with the last contacts only: these scenes read the whole of it.
      const wanted = window.location.pathname.startsWith("/negocios/") ? ["Abrir tudo", "Ver tudo"] : ["Abrir tudo"];
      for (const button of document.querySelectorAll("button")) {
        if (opened.has(button) || !wanted.includes(button.textContent ?? "") || !button.checkVisibility()) continue;
        opened.add(button);
        button.click();
      }
    }).observe(document, { childList: true, subtree: true });
  });
}
