import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { server } from "@/test/server";
import { ana, click, fail, mockSecurity, ok, renderOpenPage, renderPage } from "./test-support";

beforeEach(() => {
  server.use(...mockSecurity().handlers);
});
afterEach(() => {
  toast.dismiss();
});

const turnedOn = () => server.use(http.get("*/api/me", () => ok({ ...ana, morning_email_enabled: true })));
const choice = () => screen.findByRole("checkbox", { name: "Quero receber o e-mail da manhã" });

describe("morning e-mail", () => {
  it("is not on the page, nor asked for, while it is off for everybody", async () => {
    let asked = 0;
    server.use(
      http.get("*/api/me/morning-email", () => {
        asked += 1;
        return ok({ enabled: false });
      }),
    );
    await renderOpenPage();
    expect(await screen.findByText("ana@exemplo.com")).toBeInTheDocument();
    expect(screen.queryByText("E-mail da manhã")).not.toBeInTheDocument();
    expect(asked).toBe(0);
  });

  it("starts off, and is turned on and off", async () => {
    turnedOn();
    const bodies: unknown[] = [];
    server.use(
      http.put("*/api/me/morning-email", async ({ request }) => {
        const body = await request.json();
        bodies.push(body);
        return ok(body);
      }),
    );
    renderPage();
    expect(await choice()).not.toBeChecked();
    await userEvent.click(await choice());
    expect(await screen.findByText(/^Pronto\. O primeiro chega amanhã de manhã/)).toBeInTheDocument();
    expect(await choice()).toBeChecked();
    await userEvent.click(await choice());
    expect(await screen.findByText("E-mail da manhã desligado.")).toBeInTheDocument();
    expect(await choice()).not.toBeChecked();
    expect(bodies).toEqual([{ enabled: true }, { enabled: false }]);
  });

  it.each([
    [
      () => fail(422, "validation_error", "enabled", "O e-mail da manhã não está disponível agora."),
      "O e-mail da manhã não está disponível agora.",
    ],
    [() => HttpResponse.error(), /^Não deu para confirmar se sua escolha foi salva\./],
  ])("goes back to the saved choice and says why when saving failed", async (answer, text) => {
    turnedOn();
    server.use(http.put("*/api/me/morning-email", answer));
    renderPage();
    await userEvent.click(await choice());
    expect(await screen.findByRole("alert")).toHaveTextContent(text);
    await waitFor(async () => expect(await choice()).not.toBeChecked());
  });

  it("recovers from a load error", async () => {
    turnedOn();
    server.use(http.get("*/api/me/morning-email", () => fail(422), { once: true }));
    renderPage();
    expect(
      await screen.findByText("Não foi possível carregar sua escolha do e-mail da manhã."),
    ).toBeInTheDocument();
    await click("Tentar novamente");
    expect(await choice()).toBeInTheDocument();
  });
});
