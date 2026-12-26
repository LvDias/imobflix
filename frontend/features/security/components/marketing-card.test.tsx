import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { marketingConsentVersion } from "@/lib/legal";
import { server } from "@/test/server";
import { click, fail, mockSecurity, ok, renderPage } from "./test-support";

vi.mock("@/lib/api/send", async (original) => ({
  ...(await original<typeof import("@/lib/api/send")>()),
  confirmPerson: vi.fn(),
}));

let state: ReturnType<typeof mockSecurity>["state"];

beforeEach(() => {
  const mock = mockSecurity();
  state = mock.state;
  server.use(...mock.handlers);
});
afterEach(() => {
  toast.dismiss();
});

const consent = () => screen.findByRole("checkbox", { name: "Quero receber novidades e ofertas do Imobflix" });

describe("marketing consent", () => {
  it("starts unticked, gives consent with the version of the text and takes it back", async () => {
    const bodies: unknown[] = [];
    server.use(
      http.put("*/api/marketing-consent", async ({ request }) => {
        const body = (await request.json()) as { granted: boolean; version: string };
        bodies.push(body);
        state.marketing = { ...body, granted_at: "2026-12-22T02:30:00Z" };
        return ok(state.marketing);
      }),
    );
    renderPage();
    expect(await consent()).not.toBeChecked();
    expect(screen.queryByText(/^Autorizado em/)).not.toBeInTheDocument();
    await userEvent.click(await consent());
    expect(await screen.findByText("Autorização registrada.")).toBeInTheDocument();
    expect(await consent()).toBeChecked();
    expect(await consent()).toHaveAccessibleDescription(/^Autorizado em 21\/12\/2026\./);
    await userEvent.click(await consent());
    expect(await screen.findByText("Autorização retirada.")).toBeInTheDocument();
    expect(await consent()).not.toBeChecked();
    expect(screen.queryByText(/^Autorizado em/)).not.toBeInTheDocument();
    expect(bodies).toEqual([
      { granted: true, version: marketingConsentVersion },
      { granted: false, version: marketingConsentVersion },
    ]);
  });

  it.each([
    [
      () => fail(422, "validation_error", "marketing_consent", "O texto desta autorização mudou."),
      "O texto desta autorização mudou.",
    ],
    [() => HttpResponse.error(), /^Não deu para confirmar se a autorização foi registrada\./],
  ])("goes back to the saved choice and says why when saving failed", async (answer, text) => {
    server.use(http.put("*/api/marketing-consent", answer));
    renderPage();
    await userEvent.click(await consent());
    expect(await screen.findByRole("alert")).toHaveTextContent(text);
    await waitFor(async () => expect(await consent()).not.toBeChecked());
  });

  it("recovers from a load error", async () => {
    server.use(http.get("*/api/marketing-consent", () => fail(422), { once: true }));
    renderPage();
    expect(await screen.findByText("Não foi possível carregar sua escolha.")).toBeInTheDocument();
    await click("Tentar novamente");
    expect(await consent()).toBeInTheDocument();
  });
});
