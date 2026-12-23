import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { expect, it, vi } from "vitest";
import { server } from "@/test/server";
import type { AcceptedRule } from "../api/use-agency-rule";
import { AcceptedRulesCard } from "./accepted-rules-card";
import { AcceptedRulesPage } from "./accepted-rules-page";
import { fail, renderPage } from "./test-support";

const url = "*/api/me/rule-acceptances";
const rule = (index: number, hold_days = 90): AcceptedRule => ({
  id: `aceite-${index}`,
  workspace_name: `Imobiliária Exemplo ${index}`,
  text_version: 1,
  hold_days,
  accepted_at: "2026-12-23T17:05:00Z",
});
const list = (data: AcceptedRule[], total = data.length) =>
  HttpResponse.json({ data, meta: { page: 1, per_page: 20, total } });

it("opens the text with the deadline of that acceptance, and comes back to its button", async () => {
  server.use(http.get(url, () => list([rule(1, 30), rule(2, 1)])));
  renderPage(<AcceptedRulesPage />);
  const button = await screen.findByRole("button", {
    name: "Ler a regra de Imobiliária Exemplo 2, aceita em 23/12/2026 14:05",
  });
  expect(screen.getAllByRole("listitem")[1]).toHaveTextContent("Prazo de 1 dia · Versão 1");
  await userEvent.click(button);
  const sheet = await screen.findByRole("dialog", { name: "Regra aceita em Imobiliária Exemplo 2" });
  expect(within(sheet).getByRole("heading", { name: "Negócios retidos: até 1\u00a0dia" })).toBeInTheDocument();
  expect(within(sheet).queryByRole("checkbox")).not.toBeInTheDocument();
  await userEvent.keyboard("{Escape}");
  await waitFor(() => expect(button).toHaveFocus());
});

it("has its own empty state, error and page past the end", async () => {
  server.use(http.get(url, () => fail(422), { once: true }), http.get(url, () => list([])));
  const { unmount } = renderPage(<AcceptedRulesPage />);
  expect(await screen.findByText("Não foi possível carregar suas regras.")).toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: "Tentar novamente" }));
  expect(await screen.findByText("Nenhuma regra aceita")).toBeInTheDocument();
  unmount();
  server.use(http.get(url, ({ request }) => list(new URL(request.url).searchParams.get("page") === "1" ? [rule(1)] : [], 1)));
  renderPage(<AcceptedRulesPage />, "?pagina=9");
  await userEvent.click(await screen.findByRole("button", { name: "Ir para a primeira página" }));
  expect(await screen.findByText("Imobiliária Exemplo 1")).toBeInTheDocument();
});

it.each([
  ["hides", "nobody accepted one", () => list([]), 0],
  ["shows", "there is one", () => list([rule(1)]), 1],
  ["shows", "the read failed", () => fail(422), 1],
] as const)("%s the card in Segurança when %s", async (_verb, _when, respond, links) => {
  const asked = vi.fn(respond);
  server.use(http.get(url, asked));
  renderPage(<AcceptedRulesCard />);
  await waitFor(() => expect(asked).toHaveBeenCalled());
  await waitFor(() => expect(screen.queryAllByRole("link", { name: "Ver regras" })).toHaveLength(links));
});
