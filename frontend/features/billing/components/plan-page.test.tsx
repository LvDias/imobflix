import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { delay, http, HttpResponse } from "msw";
import { describe, expect, it } from "vitest";
import type { components } from "@/lib/api/schema";
import { server } from "@/test/server";
import { PlanPage } from "./plan-page";

type Subscription = components["schemas"]["SubscriptionDto"];

const url = "*/api/subscription";

const active: Subscription = {
  status: "active",
  plan: { name: "Plano Exemplo", published_properties_limit: null, received_leads_limit: null },
  usage: { period: "2026-12", published_properties: 0, received_leads: 0 },
};
const preparing: Subscription = { ...active, status: "preparing", plan: null };

const respond = (data: Subscription) => HttpResponse.json({ data });
const fail = (status: number) => HttpResponse.json({ error: { code: "error", message: "Erro" } }, { status });

function renderPage(assistantPercent?: number | null) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <PlanPage assistantPercent={assistantPercent} />
    </QueryClientProvider>,
  );
}

describe("PlanPage", () => {
  it("shows a busy skeleton while loading", async () => {
    server.use(http.get(url, async () => {
      await delay("infinite");
      return respond(active);
    }));
    renderPage();
    expect(screen.getByRole("heading", { level: 1, name: "Plano e uso" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Configurações" })).toHaveAttribute("href", "/configuracoes");
    expect((await screen.findByText("Carregando…")).closest("[aria-busy]")).toHaveAttribute("aria-busy", "true");
  });

  it("shows the plan name from the API, no limits and zero usage, with nothing to buy", async () => {
    server.use(http.get(url, () => respond(active)));
    const { container } = renderPage();
    expect(await screen.findByText("Plano Exemplo")).toBeInTheDocument();
    expect(screen.getByText("Sem limite de uso.")).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 2, name: "Uso em dezembro de 2026" })).toBeInTheDocument();
    expect([...container.querySelectorAll("dl > div")].map((group) => [...group.children].map((el) => el.textContent))).toEqual([
      ["Imóveis publicados", "0", "Conta quando um imóvel é publicado em um portal."],
      ["Leads recebidos", "0", "Conta quando um contato chega por um anúncio."],
    ]);
    expect(screen.getByText("Ainda não há uso neste mês.")).toBeInTheDocument();
    expect(screen.getByText("A contagem recomeça no dia 1º de cada mês.")).toBeInTheDocument();
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
    expect(screen.getAllByRole("link")).toHaveLength(1);
    expect(container).not.toHaveTextContent(/R\$|preço|pagamento|assinar|upgrade/i);
  });

  it.each([
    [37, "do limite deste mês. Recomeça em 01/01/2027."],
    [100, "O limite deste mês acabou. Volta em 01/01/2027."],
  ])("shows %i%% of the month used in the chat, and no money", async (percent, text) => {
    server.use(http.get(url, () => respond(active)));
    const { container } = renderPage(percent);
    expect((await screen.findByText("Ajuda com IA")).parentElement).toHaveTextContent(`Ajuda com IA${percent}%${text}`);
    expect(screen.queryByText("Ainda não há uso neste mês.")).not.toBeInTheDocument();
    expect(container).not.toHaveTextContent("R$");
  });

  it("shows measured usage in the month the API returns", async () => {
    server.use(
      http.get(url, () => respond({ ...active, usage: { period: "2027-01", published_properties: 1234, received_leads: 0 } })),
    );
    renderPage();
    expect(await screen.findByRole("heading", { level: 2, name: "Uso em janeiro de 2027" })).toBeInTheDocument();
    expect(screen.getByText("1.234")).toBeInTheDocument();
    expect(screen.queryByText("Ainda não há uso neste mês.")).not.toBeInTheDocument();
  });

  it.each([
    { published_properties_limit: 10, received_leads_limit: null },
    { published_properties_limit: null, received_leads_limit: 0 },
  ])("does not say the plan is unlimited with %o", async (limits) => {
    server.use(http.get(url, () => respond({ ...active, plan: { name: "Plano Exemplo", ...limits } })));
    renderPage();
    expect(await screen.findByText("Plano Exemplo")).toBeInTheDocument();
    expect(screen.queryByText("Sem limite de uso.")).not.toBeInTheDocument();
  });

  it("says the plan is being prepared and loads it on Atualizar", async () => {
    let calls = 0;
    let finish = () => {};
    const wait = new Promise<void>((resolve) => (finish = resolve));
    server.use(http.get(url, async () => {
      if (++calls === 1) return respond(preparing);
      await wait;
      return respond(active);
    }));
    renderPage();
    expect(await screen.findByText("Estamos preparando seu plano.")).toBeInTheDocument();
    expect(screen.getByText("Atualize em alguns instantes.")).toBeInTheDocument();
    expect(screen.queryByText(/^Uso em/)).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Atualizar" }));
    const button = await screen.findByRole("button", { name: "Atualizando…" });
    expect(button).toHaveAttribute("aria-disabled", "true");
    await userEvent.click(button);
    finish();
    expect(await screen.findByText("Plano Exemplo")).toBeInTheDocument();
    expect(calls).toBe(2);
  });

  it("keeps keyboard focus in the page when Atualizar loads the plan", async () => {
    let calls = 0;
    server.use(http.get(url, () => respond(++calls === 1 ? preparing : active)));
    renderPage();
    (await screen.findByRole("button", { name: "Atualizar" })).focus();
    await userEvent.keyboard("{Enter}");
    expect(await screen.findByText("Plano Exemplo")).toBeInTheDocument();
    expect(document.activeElement).not.toBe(document.body);
    expect(document.activeElement?.tagName).toMatch(/^H[12]$/);
  });

  it("shows a retryable error on 5xx and recovers", async () => {
    let calls = 0;
    server.use(http.get(url, () => (++calls === 1 ? fail(500) : respond(active))));
    renderPage();
    const alert = await screen.findByRole("alert");
    expect(within(alert).getByText("Não foi possível carregar seu plano.")).toBeInTheDocument();
    await userEvent.click(within(alert).getByRole("button", { name: "Tentar novamente" }));
    expect(await screen.findByText("Plano Exemplo")).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 2, name: "Seu plano" })).toHaveFocus();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("keeps focus on the page when Atualizar and the next retry both fail", async () => {
    let calls = 0;
    server.use(http.get(url, () => (++calls === 1 ? respond(preparing) : calls < 4 ? fail(500) : respond(active))));
    renderPage();
    await userEvent.click(await screen.findByRole("button", { name: "Atualizar" }));
    expect(await screen.findByRole("alert")).toHaveFocus();
    const retry = screen.getByRole("button", { name: "Tentar novamente" });
    await userEvent.click(retry);
    await waitFor(() => expect(calls).toBe(3));
    await waitFor(() => expect(retry).toHaveAttribute("aria-disabled", "false"));
    expect(retry).toHaveFocus();
    await userEvent.click(retry);
    expect(await screen.findByRole("heading", { level: 2, name: "Seu plano" })).toHaveFocus();
  });

  it("keeps focus on the page when a retry without any data fails again", async () => {
    let calls = 0;
    server.use(http.get(url, async () => {
      calls++;
      await delay(50);
      return fail(500);
    }));
    renderPage();
    expect(await screen.findByRole("alert")).not.toHaveFocus();
    await userEvent.click(screen.getByRole("button", { name: "Tentar novamente" }));
    await waitFor(() => expect(calls).toBe(2));
    await waitFor(() => expect(screen.getByRole("alert")).toHaveFocus());
  });

  it("shows a retryable error on a network failure", async () => {
    server.use(http.get(url, () => HttpResponse.error()));
    renderPage();
    expect(await screen.findByText("Não foi possível carregar seu plano.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar novamente" })).toBeInTheDocument();
  });

  it("shows how long to wait when the API says so", async () => {
    server.use(http.get(url, () => new HttpResponse(null, { status: 429, headers: { "Retry-After": "120" } })));
    renderPage();
    expect(await screen.findByText("Muitas tentativas. Tente de novo em 2 minutos.")).toBeInTheDocument();
  });

  it("shows the 429 text with a retry", async () => {
    server.use(http.get(url, () => fail(429)));
    renderPage();
    expect(await screen.findByText("Muitas tentativas. Aguarde um pouco e tente de novo.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar novamente" })).toBeInTheDocument();
  });

  it.each([401, 403])("shows access denied without retry on %i", async (status) => {
    server.use(http.get(url, () => fail(status)));
    renderPage();
    const alert = await screen.findByRole("alert");
    expect(within(alert).getByText("Acesso não permitido")).toBeInTheDocument();
    expect(within(alert).getByText("Você não tem permissão para ver esta página.")).toBeInTheDocument();
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
  });
});
