import { screen } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { replaceDocument } from "@/lib/session";
import { server } from "@/test/server";
import { button, click, fail, mockSecurity, renderOpenPage, type, wrongPassword } from "./test-support";

vi.mock("@/lib/session", async (original) => ({
  ...(await original<typeof import("@/lib/session")>()),
  replaceDocument: vi.fn(),
}));
vi.mock("@/lib/api/send", async (original) => ({
  ...(await original<typeof import("@/lib/api/send")>()),
  confirmPerson: vi.fn(),
}));

beforeEach(() => {
  server.use(...mockSecurity().handlers);
});
afterEach(() => {
  toast.dismiss();
  vi.mocked(replaceDocument).mockReset();
});

describe("password", () => {
  const open = async () => {
    await renderOpenPage();
    await click("Alterar senha");
    expect(screen.getByLabelText("Senha atual")).toHaveFocus();
  };

  it("changes the password, tells the result and returns focus", async () => {
    const bodies: unknown[] = [];
    server.use(
      http.put("*/api/password", async ({ request }) => {
        bodies.push(await request.json());
        return new HttpResponse(null, { status: 204 });
      }),
    );
    await open();
    await type("Senha atual", "antiga");
    await type("Nova senha", "senhalonga1!");
    await click("Alterar senha");
    expect(await screen.findByText("Senha alterada. As outras sessões foram encerradas.")).toBeInTheDocument();
    expect(bodies).toEqual([{ current_password: "antiga", password: "senhalonga1!" }]);
    expect(screen.queryByLabelText("Nova senha")).not.toBeInTheDocument();
    expect(await button("Alterar senha")).toHaveFocus();
  });

  it("checks the rules before sending, and shows a wrong current password on its field without signing out", async () => {
    const change = vi.fn(wrongPassword);
    server.use(http.put("*/api/password", change));
    await open();
    await type("Senha atual", "errada");
    await type("Nova senha", "senhalonga1");
    await click("Alterar senha");
    expect(await screen.findByText("Inclua pelo menos um caractere especial, como ! @ # ?")).toBeInTheDocument();
    expect(change).not.toHaveBeenCalled();
    await type("Nova senha", "!");
    await click("Alterar senha");
    expect(await screen.findByText("Senha incorreta.")).toBeInTheDocument();
    expect(screen.getByLabelText("Senha atual")).toHaveFocus();
    expect(screen.getByLabelText("Senha atual")).toHaveAttribute("aria-invalid", "true");
    expect(screen.queryByText(/^Não deu para confirmar/)).not.toBeInTheDocument();
    expect(replaceDocument).not.toHaveBeenCalled();
  });

  it.each([
    [() => fail(429, "rate_limited", null, "Muitas", 61), "Muitas tentativas. Tente de novo em 2 minutos."],
    [() => fail(500), /^Não deu para confirmar se a senha foi alterada\. Para conferir, saia/],
    [() => HttpResponse.error(), /^Verifique sua conexão\. Não deu para confirmar se a senha foi alterada\./],
  ])("shows other failures in the form and keeps the values", async (answer, text) => {
    server.use(http.put("*/api/password", answer));
    await open();
    await type("Senha atual", "antiga");
    await type("Nova senha", "senhalonga1!");
    await click("Alterar senha");
    expect(await screen.findByRole("alert")).toHaveTextContent(text);
    expect(screen.getByLabelText("Nova senha")).toHaveValue("senhalonga1!");
  });

  it("keeps the doubt of a lost answer beside every later refusal, also after closing the form, until it works", async () => {
    const doubt = /Se não funcionar, use a de antes\.$/;
    const answers = [
      () => HttpResponse.error(),
      wrongPassword,
      () => fail(429, "rate_limited", null, "Muitas", 61),
      () => new HttpResponse(null, { status: 204 }),
    ];
    const change = vi.fn(() => answers[change.mock.calls.length - 1]!());
    server.use(http.put("*/api/password", change));
    await open();
    expect(screen.queryByText(doubt)).not.toBeInTheDocument();
    await type("Senha atual", "antiga");
    await type("Nova senha", "senhalonga1!");
    await click("Alterar senha");
    expect(await screen.findByRole("alert")).toHaveTextContent(doubt);
    await click("Alterar senha");
    expect(await screen.findByText("Senha incorreta.")).toBeInTheDocument();
    expect(screen.getByText(doubt)).toBeInTheDocument();
    expect(screen.getByLabelText("Senha atual")).toHaveFocus();
    await click("Alterar senha");
    expect(await screen.findByText(/^Muitas tentativas/)).toBeInTheDocument();
    expect(screen.getByText(doubt)).toBeInTheDocument();
    await click("Cancelar");
    await click("Alterar senha");
    expect(screen.getByText(doubt)).toBeInTheDocument();
    expect(change).toHaveBeenCalledTimes(3);
    await type("Senha atual", "senhalonga1!");
    await type("Nova senha", "outralonga1!");
    await click("Alterar senha");
    expect(await screen.findByText(/^Senha alterada\./)).toBeInTheDocument();
    await click("Alterar senha");
    expect(screen.queryByText(doubt)).not.toBeInTheDocument();
  });
});
