import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { replaceDocument } from "@/lib/session";
import { server } from "@/test/server";
import { ana, button, click, fail, mockSecurity, ok, renderOpenPage, type, wrongPassword } from "./test-support";

vi.mock("@/lib/session", async (original) => ({
  ...(await original<typeof import("@/lib/session")>()),
  replaceDocument: vi.fn(),
}));
vi.mock("@/lib/api/send", async (original) => ({
  ...(await original<typeof import("@/lib/api/send")>()),
  confirmPerson: vi.fn(),
}));

const soon = () => new Date(Date.now() + 60_000).toISOString();
const sent = (address: string) => ok({ address, code_expires_at: soon(), resend_available_at: soon() });

beforeEach(() => {
  server.use(...mockSecurity().handlers);
});
afterEach(() => {
  toast.dismiss();
  vi.mocked(replaceDocument).mockReset();
});

describe("e-mail and phone", () => {
  const start = async (field: "e-mail" | "celular", address: string) => {
    const page = await renderOpenPage();
    await click(`Alterar ${field}`);
    await type(field === "e-mail" ? "Novo e-mail" : "Novo celular com DDD", address);
    await type("Senha atual", "senha");
    await click("Enviar código");
    return page;
  };

  it("changes the e-mail only after the code, and offers to end the sessions", async () => {
    const bodies: unknown[] = [];
    server.use(
      http.put("*/api/contact-changes/email", async ({ request }) => {
        bodies.push(await request.json());
        return sent("nova@exemplo.com");
      }),
      http.post("*/api/contact-changes/email/confirm", async ({ request }) => {
        bodies.push(await request.json());
        return ok({ email: "nova@exemplo.com", phone: ana.phone });
      }),
    );
    await start("e-mail", "nova@exemplo.com");
    expect(await screen.findByText(/^Se este e-mail puder ser usado, o código chega/)).toBeInTheDocument();
    expect(screen.getByText("ana@exemplo.com")).toBeInTheDocument();
    expect(screen.getByLabelText("Código do e-mail")).toHaveFocus();
    await type("Código do e-mail", "123 456");
    await click("Confirmar");
    expect(await screen.findByText("E-mail alterado.")).toBeInTheDocument();
    expect(screen.getByText("Avisamos no seu e-mail anterior.")).toBeInTheDocument();
    expect(screen.getByText("nova@exemplo.com")).toBeInTheDocument();
    expect(bodies).toEqual([{ email: "nova@exemplo.com", current_password: "senha" }, { code: "123456" }]);
    expect(await button("Alterar e-mail")).toHaveFocus();
    expect(screen.getAllByRole("button", { name: "Encerrar todas as sessões" })).toHaveLength(2);
  });

  describe("the answer of ending all sessions, after the change", () => {
    const ways = {
      "another form open": () => click("Alterar celular"),
      "the page left": async (page: Awaited<ReturnType<typeof renderOpenPage>>) => page.unmount(),
    };
    const notices = () => toast.getToasts().map((shown) => ("title" in shown ? shown.title : undefined));

    async function confirmAndGo(way: keyof typeof ways) {
      let answer: (response: Response) => void = () => {};
      server.use(
        http.put("*/api/contact-changes/email", () => sent("nova@exemplo.com")),
        http.post("*/api/contact-changes/email/confirm", () => ok({ email: "nova@exemplo.com", phone: ana.phone })),
        http.delete("*/api/sessions", () => new Promise<Response>((resolve) => (answer = resolve))),
      );
      const page = await start("e-mail", "nova@exemplo.com");
      await screen.findByLabelText("Código do e-mail");
      await type("Código do e-mail", "123456");
      await click("Confirmar");
      await screen.findByText("Avisamos no seu e-mail anterior.");
      const row = within(screen.getByRole("region", { name: "E-mail e celular" }));
      await userEvent.click(row.getByRole("button", { name: "Encerrar todas as sessões" }));
      await click("Encerrar todas");
      await row.findByRole("button", { name: "Encerrando…" });
      await ways[way](page);
      expect(replaceDocument).not.toHaveBeenCalled();
      return (response: Response) => answer(response);
    }

    const everyWay = Object.keys(ways) as (keyof typeof ways)[];

    it.each(everyWay)("goes to the sign-in, with %s", async (way) => {
      const answer = await confirmAndGo(way);
      answer(new HttpResponse(null, { status: 204 }));
      await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/entrar?aviso=sessoes-encerradas"));
    });

    it.each(everyWay)("says that it was refused, with %s", async (way) => {
      const answer = await confirmAndGo(way);
      answer(fail(403));
      await waitFor(() => expect(notices()).toContain("Você não tem permissão para fazer isso."));
      expect(replaceDocument).not.toHaveBeenCalled();
    });

    it.each(everyWay)("says that nobody knows when the answer is lost, with %s", async (way) => {
      const answer = await confirmAndGo(way);
      answer(HttpResponse.error());
      await waitFor(() =>
        expect(notices()).toContainEqual(expect.stringMatching(/^Não deu para confirmar se as sessões foram encerradas\./)),
      );
    });
  });

  it("puts the refusals of the first step on their fields", async () => {
    server.use(
      http.put("*/api/contact-changes/email", () => fail(422, "validation_error", "email", "Este já é o seu e-mail.")),
    );
    await start("e-mail", "ana@exemplo.com");
    expect(await screen.findByText("Este já é o seu e-mail.")).toBeInTheDocument();
    server.use(http.put("*/api/contact-changes/email", wrongPassword));
    await click("Enviar código");
    expect(await screen.findByText("Senha incorreta.")).toBeInTheDocument();
    expect(screen.getByLabelText("Senha atual")).toHaveFocus();
  });

  it("goes on to the code when only the sending failed, and can resend at once", async () => {
    server.use(
      http.put("*/api/contact-changes/phone", () => fail(502, "external_service_error")),
      http.post("*/api/contact-changes/phone/codes", () => sent("+5511988887777")),
    );
    await start("celular", "11988887777");
    expect(await screen.findByRole("alert")).toHaveTextContent(/^Não conseguimos enviar pelo WhatsApp\./);
    expect(screen.queryByText(/^Código enviado/)).not.toBeInTheDocument();
    await click("Reenviar código");
    expect(await screen.findByText("Novo código enviado. O anterior não vale mais.")).toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(screen.getByLabelText("Código do celular")).toHaveAttribute("autocomplete", "one-time-code");
  });

  it("never says that it failed when an answer was lost, in each step", async () => {
    server.use(http.put("*/api/contact-changes/phone", () => fail(500, "internal")));
    await start("celular", "11988887777");
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Não deu para confirmar se o código foi enviado. Toque de novo em Enviar código; se chegar mais de um, use o último.",
    );
    server.use(
      http.put("*/api/contact-changes/phone", () => ok({ address: "+5511988887777", code_expires_at: soon(), resend_available_at: null })),
      http.post("*/api/contact-changes/phone/codes", () => fail(500, "internal")),
      http.post("*/api/contact-changes/phone/confirm", () => fail(500, "internal")),
    );
    await click("Enviar código");
    await click("Reenviar código");
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Não deu para confirmar se o código foi enviado. Veja se ele chegou antes de pedir outro: só o último código vale.",
    );
    await type("Código do celular", "123456");
    await click("Confirmar");
    expect(await screen.findByText(/^Não deu para confirmar se o celular foi alterado\. Confira o valor atual/)).toBeInTheDocument();
  });

  it("stays on the first step when a limit refused the change", async () => {
    server.use(http.put("*/api/contact-changes/phone", () => fail(429, "daily_limit_reached", null, "Limite", 3600)));
    await start("celular", "11988887777");
    expect(await screen.findByRole("alert")).toHaveTextContent("Você atingiu o limite de códigos de hoje.");
    expect(screen.getByLabelText("Novo celular com DDD")).toHaveValue("(11) 98888-7777");
  });

  it("keeps the code step on a wrong code and starts again when the phone is in use or the change is gone", async () => {
    server.use(
      http.put("*/api/contact-changes/phone", () => sent("+5511988887777")),
      http.post("*/api/contact-changes/phone/confirm", () => fail(422, "code_invalid", "code", "Código incorreto.")),
    );
    await start("celular", "11988887777");
    await screen.findByLabelText("Código do celular");
    await type("Código do celular", "111111");
    await click("Confirmar");
    expect(await screen.findByText("Código incorreto.")).toBeInTheDocument();
    expect(screen.getByLabelText("Código do celular")).toHaveFocus();

    const inUse = "Este celular já está em uso em outro cadastro. Use outro número.";
    server.use(
      http.post("*/api/contact-changes/phone/confirm", () => fail(422, "validation_error", "phone", inUse)),
    );
    await click("Confirmar");
    expect(await screen.findByText(inUse)).toBeInTheDocument();
    expect(screen.getByLabelText("Novo celular com DDD")).toHaveValue("");
    expect(screen.getByLabelText("Senha atual")).toHaveValue("");

    server.use(http.post("*/api/contact-changes/phone/confirm", () => fail(404, "not_found")));
    await type("Novo celular com DDD", "11988887777");
    await type("Senha atual", "senha");
    await click("Enviar código");
    await screen.findByLabelText("Código do celular");
    await type("Código do celular", "111111");
    await click("Confirmar");
    expect(await screen.findByRole("alert")).toHaveTextContent(/^Esta alteração não está mais aberta\./);
  });

  it("keeps one form open at a time and drops what was typed", async () => {
    await renderOpenPage();
    await click("Alterar e-mail");
    await type("Senha atual", "segredo");
    await click("Alterar senha");
    expect(screen.queryByLabelText("Novo e-mail")).not.toBeInTheDocument();
    expect(screen.getByLabelText("Senha atual")).toHaveValue("");
    await click("Cancelar");
    expect(await button("Alterar senha")).toHaveFocus();
  });
});
