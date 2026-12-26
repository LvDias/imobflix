import { QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { describe, expect, it } from "vitest";
import { createQueryClient } from "@/components/shared/providers";
import { server } from "@/test/server";
import { RequestPage } from "./request-page";

const fail = (status: number, field: string | null = null, message = "Erro", headers = {}) =>
  HttpResponse.json({ error: { code: status === 429 ? "rate_limited" : "error", message, field } }, { status, headers });
const noContent = () => new HttpResponse(null, { status: 204 });

function mockRequests(...answers: (() => Response)[]) {
  const bodies: unknown[] = [];
  server.use(
    http.post("*/api/password-recoveries", async ({ request }) => {
      bodies.push(await request.json());
      return (answers[bodies.length - 1] ?? noContent)();
    }),
  );
  return bodies;
}

function renderPage() {
  render(
    <QueryClientProvider client={createQueryClient()}>
      <RequestPage />
    </QueryClientProvider>,
  );
}

const email = () => screen.getByLabelText("E-mail");

async function request(address = "ana@exemplo.com") {
  await userEvent.type(email(), address);
  await userEvent.click(screen.getByRole("button", { name: "Enviar link" }));
}

describe("RequestPage", () => {
  it("shows one neutral message, resends on request and goes back to an empty form", async () => {
    const bodies = mockRequests();
    renderPage();
    expect(email()).toHaveAttribute("autocomplete", "username");
    expect(screen.getByRole("link", { name: "Voltar para Entrar" })).toHaveAttribute("href", "/entrar");
    await request(" ana@exemplo.com ");
    expect(await screen.findByRole("heading", { level: 1, name: "Confira seu e-mail" })).toBeInTheDocument();
    expect(
      screen.getByText(
        "Se ana@exemplo.com tiver um cadastro, o link chega em alguns minutos. Ele vale por 90 minutos e funciona uma vez.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("status")).toBeEmptyDOMElement();

    await userEvent.click(screen.getByRole("button", { name: "Enviar de novo" }));
    await waitFor(() => expect(screen.getByRole("status")).toHaveTextContent("Pedido enviado."));
    expect(bodies).toEqual([{ email: "ana@exemplo.com" }, { email: "ana@exemplo.com" }]);

    await userEvent.click(screen.getByRole("button", { name: "Usar outro e-mail" }));
    expect(screen.getByRole("heading", { level: 1, name: "Recuperar senha" })).toBeInTheDocument();
    expect(email()).toHaveValue("");
  });

  it.each(["", "ana", "ana@exemplo"])("refuses the e-mail '%s' without calling the API", async (address) => {
    const bodies = mockRequests();
    renderPage();
    if (address) await userEvent.type(email(), address);
    await userEvent.click(screen.getByRole("button", { name: "Enviar link" }));
    expect(await screen.findByText("Informe um e-mail válido, como nome@exemplo.com.")).toBeInTheDocument();
    expect(email()).toHaveFocus();
    expect(bodies).toEqual([]);
  });

  it("ignores a second submit while the first is on its way", async () => {
    const bodies = mockRequests();
    renderPage();
    await userEvent.type(email(), "ana@exemplo.com{Enter}{Enter}");
    expect(await screen.findByRole("heading", { name: "Confira seu e-mail" })).toBeInTheDocument();
    expect(bodies).toHaveLength(1);
  });

  it("puts a 422 on the e-mail field", async () => {
    mockRequests(() => fail(422, "email", "Texto da API"));
    renderPage();
    await request();
    await waitFor(() => expect(email()).toHaveAccessibleDescription("Texto da API"));
    expect(email()).toHaveFocus();
    await userEvent.type(email(), ".br");
    expect(email()).not.toHaveAccessibleDescription();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it.each([
    ["429", () => fail(429, null, "Erro", { "Retry-After": "3000" }), "Muitas tentativas. Tente de novo em 50 minutos."],
    ["5xx", () => fail(500), "Não deu para confirmar se o pedido foi enviado. Veja se o e-mail chegou antes de pedir de novo."],
    ["network failure", () => HttpResponse.error(), "Não deu para confirmar se o pedido foi enviado. Verifique sua conexão e veja se o e-mail chegou antes de pedir de novo."],
  ])("on a %s says why, on the first request and on a resend", async (_name, answer, text) => {
    mockRequests(answer, noContent, answer);
    renderPage();
    await request();
    expect(within(await screen.findByRole("alert")).getByText(text)).toBeInTheDocument();
    expect(email()).toHaveValue("ana@exemplo.com");
    await userEvent.click(screen.getByRole("button", { name: "Enviar link" }));
    await userEvent.click(await screen.findByRole("button", { name: "Enviar de novo" }));
    expect(within(await screen.findByRole("alert")).getByText(text)).toBeInTheDocument();
    expect(screen.getByRole("status")).toBeEmptyDOMElement();
  });

  it("on a 429 also sends the person to the last link that arrived, whatever the e-mail", async () => {
    const hint = "Se já chegou um link no seu e-mail ou no spam, abra o mais recente: ele pode ainda valer.";
    mockRequests(() => fail(429), noContent, () => fail(429));
    renderPage();
    await request();
    expect(within(await screen.findByRole("alert")).getByText(hint)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Enviar link" }));
    await userEvent.click(await screen.findByRole("button", { name: "Enviar de novo" }));
    expect(within(await screen.findByRole("alert")).getByText(hint)).toBeInTheDocument();
  });
});
