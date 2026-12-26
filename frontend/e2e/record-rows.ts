import { expect, type BrowserContext, type Page } from "@playwright/test";

// The blocks of a property start as closed rows. A page that the person comes back to may have them open already.
export async function openAll(page: Page) {
  const button = page.getByRole("button", { name: /^(Abrir|Fechar) tudo$/ });
  if ((await button.textContent()) === "Abrir tudo") await button.click();
  await expect(button).toHaveText("Fechar tudo");
}

// For the scenes of the record of a customer or of a deal that are about something else: opens its rows as soon as each page shows them.
export async function openRecordRows(context: BrowserContext) {
  await context.addInitScript(() => {
    const opened = new WeakSet<Element>();
    new MutationObserver(() => {
      if (!/^\/(clientes|negocios)\/[^/]+$/.test(window.location.pathname)) return;
      for (const button of document.querySelectorAll("button")) {
        if (opened.has(button) || button.textContent !== "Abrir tudo" || !button.checkVisibility()) continue;
        opened.add(button);
        button.click();
      }
    }).observe(document, { childList: true, subtree: true });
  });
}
