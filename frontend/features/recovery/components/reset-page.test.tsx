import { QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { afterEach, describe, expect, it, vi } from "vitest";
import { createQueryClient } from "@/components/shared/providers";
import { replaceDocument } from "@/lib/session";
import { server } from "@/test/server";
import { ResetPage } from "./reset-page";

vi.mock("@/lib/session", async (original) => ({
  ...(await original<typeof import("@/lib/session")>()),
  replaceDocument: vi.fn(),
}));

const fail = (status: number, field: string | null = null, message = "Erro", headers = {}) =>
  HttpResponse.json({ error: { code: status === 429 ? "rate_limited" : "error", message, field } }, { status, headers });
const noContent = () => new HttpResponse(null, { status: 204 });

function mockResets(...answers: (() => Response)[]) {
  const bodies: unknown[] = [];
  server.use(
    http.post("*/api/password-resets", async ({ request }) => {
      bodies.push(await request.json());
      return (answers[bodies.length - 1] ?? noContent)();
    }),
  );
  return bodies;
}

function renderPage(hash = "#token=abc") {
  window.history.replaceState(null, "", `/redefinir-senha${hash}`);
  render(
    <QueryClientProvider client={createQueryClient()}>
      <ResetPage />
    </QueryClientProvider>,
  );
}

const password = () => screen.getByLabelText("Nova senha");
const invalid = () => screen.findByRole("heading", { level: 1, name: "Este link não vale mais" });

async function save(value = "senhalonga1!") {
  await waitFor(() => expect(password()).toBeEnabled());
  await userEvent.clear(password());
  await userEvent.type(password(), value);
  await userEvent.click(screen.getByRole("button", { name: "Salvar nova senha" }));
}

afterEach(() => vi.mocked(replaceDocument).mockReset());

describe("ResetPage", () => {
  it("takes the token out of the address at once and sends it only on save", async () => {
    const bodies = mockResets();
    renderPage();
    await waitFor(() => expect(password()).toBeEnabled());
    expect(window.location.href).toBe("http://localhost:3000/redefinir-senha");
    expect(password()).toHaveAttribute("autocomplete", "new-password");
    expect(password().closest("form")).toHaveAttribute("method", "post");
    expect(bodies).toEqual([]);
    await save();
    await waitFor(() => expect(replaceDocument).toHaveBeenCalledWith("/entrar?aviso=senha-alterada"));
    expect(bodies).toEqual([{ token: "abc", password: "senhalonga1!" }]);
    expect(screen.getByRole("button", { name: "Salvando…" })).toHaveAttribute("aria-disabled", "true");
  });

  it.each(["", "#token=", "#outro=abc"])("with the fragment '%s' says that the link is not valid", async (hash) => {
    renderPage(hash);
    expect(await invalid()).toBeInTheDocument();
    expect(screen.getByText("Ele pode ter expirado ou já ter sido usado.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Pedir novo link" })).toHaveAttribute("href", "/recuperar-senha");
    expect(screen.queryByLabelText("Nova senha")).not.toBeInTheDocument();
  });

  it("on 404 gives way to the same message, and a new link in the same tab opens the form again", async () => {
    const bodies = mockResets(() => fail(404));
    renderPage();
    await save();
    expect(await invalid()).toBeInTheDocument();
    window.history.replaceState(null, "", "/redefinir-senha#token=novo");
    fireEvent(window, new Event("hashchange"));
    await save();
    await waitFor(() => expect(replaceDocument).toHaveBeenCalled());
    expect(bodies[1]).toEqual({ token: "novo", password: "senhalonga1!" });
    expect(window.location.hash).toBe("");
  });

  it.each([
    ["{Enter}", "Preencha este campo."],
    [`${"a".repeat(128)}!`, "Use no máximo 128 caracteres."],
    ["curta!", "Use pelo menos 10 caracteres."],
    ["senhalonga12", "Inclua pelo menos um caractere especial, como ! @ # ?"],
  ])("refuses the password %s without calling the API", async (value, text) => {
    const bodies = mockResets();
    renderPage();
    await save(value);
    expect(await screen.findByText(text)).toBeInTheDocument();
    expect(password()).toHaveFocus();
    expect(bodies).toEqual([]);
  });

  it("ignores a second submit while the first is on its way", async () => {
    const bodies = mockResets();
    renderPage();
    await waitFor(() => expect(password()).toBeEnabled());
    await userEvent.type(password(), "senhalonga1!{Enter}{Enter}");
    await waitFor(() => expect(replaceDocument).toHaveBeenCalled());
    expect(bodies).toHaveLength(1);
  });

  it("keeps the link usable after a 422", async () => {
    const bodies = mockResets(() => fail(422, "password", "Esta senha é muito comum. Escolha outra."));
    renderPage();
    await save("password123!");
    expect(await screen.findByText("Esta senha é muito comum. Escolha outra.")).toBeInTheDocument();
    expect(password()).toHaveFocus();
    await userEvent.type(password(), "x");
    expect(password()).toHaveAttribute("aria-invalid", "false");
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    await save();
    await waitFor(() => expect(replaceDocument).toHaveBeenCalled());
    expect(bodies[1]).toEqual({ token: "abc", password: "senhalonga1!" });
  });

  it.each([
    ["429", () => fail(429, null, "Erro", { "Retry-After": "60" }), "Muitas tentativas. Tente de novo em 1 minuto."],
    ["5xx", () => fail(500), "Não deu para confirmar se a senha foi alterada. Tente entrar com a senha nova."],
    ["network failure", () => HttpResponse.error(), "Verifique sua conexão. Não deu para confirmar se a senha foi alterada. Tente entrar com a senha nova."],
  ])("on a %s says why and keeps the password", async (_name, answer, text) => {
    mockResets(answer);
    renderPage();
    await save();
    const alert = await screen.findByRole("alert");
    expect(within(alert).getByText(text)).toBeInTheDocument();
    await waitFor(() => expect(alert.parentElement).toHaveFocus());
    expect(password()).toHaveValue("senhalonga1!");
    expect(replaceDocument).not.toHaveBeenCalled();
    expect(screen.queryAllByRole("link", { name: "Entrar" })).toHaveLength(_name === "429" ? 0 : 1);
  });

  it("keeps the focus on the password refused after a lost answer, with the doubt still there", async () => {
    mockResets(() => HttpResponse.error(), () => fail(422, "password", "Esta senha é muito comum. Escolha outra."));
    renderPage();
    await save();
    await screen.findByRole("alert");
    await save("password123!");
    expect(await screen.findByText("Esta senha é muito comum. Escolha outra.")).toBeInTheDocument();
    expect(await screen.findByText(/^Não deu para confirmar/)).toBeInTheDocument();
    expect(password()).toHaveFocus();
  });

  it("says that the first try may have worked when the same link is refused after a lost answer, and only then", async () => {
    const mayHaveWorked =
      "A tentativa anterior pode ter dado certo. Tente entrar com a senha nova. Se não funcionar, peça um novo link.";
    const openLink = (token: string) => {
      window.history.replaceState(null, "", `/redefinir-senha#token=${token}`);
      fireEvent(window, new Event("hashchange"));
    };
    mockResets(() => HttpResponse.error(), () => fail(404), () => fail(404));
    renderPage();
    await save();
    await screen.findByRole("alert");
    await save();
    expect(await invalid()).toBeInTheDocument();
    expect(screen.getByText(mayHaveWorked)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Entrar" })).toHaveAttribute("href", "/entrar");
    expect(screen.getByRole("link", { name: "Entrar" })).toHaveAttribute("data-variant", "default");
    expect(screen.getByRole("link", { name: "Pedir novo link" })).toHaveAttribute("data-variant", "outline");
    openLink("novo");
    await waitFor(() => expect(password()).toBeEnabled());
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Entrar" })).not.toBeInTheDocument();
    await save();
    expect(await invalid()).toBeInTheDocument();
    expect(screen.queryByText(mayHaveWorked)).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Pedir novo link" })).toHaveAttribute("data-variant", "default");
    expect(screen.queryByRole("link", { name: "Entrar" })).not.toBeInTheDocument();
  });
});
