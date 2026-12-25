import { act, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { createRef, useState } from "react";
import { beforeEach, expect, it, vi } from "vitest";
import { server } from "@/test/server";
import { list, renderSignedIn } from "../../shared/test-support";
import type { Development } from "../api/use-developments";
import { developmentSummary, inventado, twoBedrooms } from "../test-support";
import { DevelopmentSearch } from "./development-search";
import { PlanChoice } from "./plan-choice";

const store = { ...twoBedrooms, id: "loja", name: "Loja", category: "store" as const, availability: "unavailable" as const, bedrooms: null, suites: null, price: null };
let saved: Development;
const onPick = vi.fn<(picked: unknown) => void>();

beforeEach(() => {
  onPick.mockReset();
  saved = { ...inventado, floor_plans: [twoBedrooms, store] };
  server.use(http.get(`*/api/developments/${inventado.id}`, () => HttpResponse.json({ data: saved })));
});

function Plans() {
  const [value, setValue] = useState<Parameters<Parameters<typeof PlanChoice>[0]["onChange"]>[0] | null>(null);
  return (
    <PlanChoice
      developmentId={inventado.id}
      value={value}
      onChange={(choice) => {
        setValue(choice);
        onPick(choice);
      }}
    />
  );
}

it("finds a development by its name or developer", async () => {
  const asked: (string | null)[] = [];
  server.use(
    http.get("*/api/developments", ({ request }) => {
      const params = new URL(request.url).searchParams;
      asked.push(params.get("text"), params.get("per_page"));
      return list([developmentSummary()]);
    }),
  );
  renderSignedIn(<DevelopmentSearch onPick={onPick} />, undefined, true, true);
  const field = screen.getByLabelText("Buscar por empreendimento ou construtora");
  await userEvent.type(field, "11144477735");
  expect(await screen.findByText("Aqui não dá para buscar por CPF ou CNPJ.")).toBeInTheDocument();
  await userEvent.clear(field);
  await userEvent.type(field, "inv");
  expect(await screen.findByText("1 empreendimento encontrado.")).toBeInTheDocument();
  expect(asked).toEqual(["inv", "5"]);
  const row = within(screen.getByRole("list", { name: "Empreendimentos encontrados" })).getByRole("button");
  expect(row).toHaveTextContent("Construtora Exemplo · Setor Bueno");
  expect(row).toHaveTextContent("a partir de R$ 596.000,00");
  expect(screen.getByRole("link", { name: /Cadastrar empreendimento/ })).toHaveAttribute(
    "href",
    "/imoveis/empreendimentos?novo=1",
  );
  await userEvent.click(row);
  expect(onPick).toHaveBeenCalledExactlyOnceWith({
    id: inventado.id,
    name: inventado.name,
    developer_name: "Construtora Exemplo",
  });
});

it("gives what the deal copies from each floor plan", async () => {
  renderSignedIn(<Plans />, undefined, true, true);
  const plan = await screen.findByRole("radio", { name: /^2 quartos com suíte/ });
  expect(plan).toHaveAccessibleDescription("65 m² · 2 quartos · 1 vaga · R$ 596.000,00 · Disponível");
  await userEvent.click(plan);
  expect(plan).toBeChecked();
  expect(onPick).toHaveBeenLastCalledWith({
    plan: { id: twoBedrooms.id, name: twoBedrooms.name },
    use: "residential",
    type: "Apartamento",
    price: { price_cents: 59_600_000, expired_on: null },
    is_unavailable: false,
  });
  await userEvent.click(screen.getByRole("radio", { name: /^Loja/ }));
  expect(onPick).toHaveBeenLastCalledWith(
    expect.objectContaining({ use: "commercial", price: null, is_unavailable: true }),
  );
  await userEvent.click(screen.getByRole("radio", { name: "Ainda não sei" }));
  expect(onPick).toHaveBeenLastCalledWith(
    expect.objectContaining({ plan: null, use: "residential", type: "Apartamento", price: null }),
  );
});

it("says why nothing can be chosen while the floor plans load, or when they fail", async () => {
  let answer = () => {};
  const held = new Promise<void>((resolve) => (answer = resolve));
  server.use(
    http.get(`*/api/developments/${inventado.id}`, async () => {
      await held;
      return HttpResponse.json({}, { status: 400 });
    }),
  );
  const areaRef = createRef<{ focus: () => void }>();
  renderSignedIn(
    <PlanChoice
      ref={areaRef}
      developmentId={inventado.id}
      value={null}
      onChange={onPick}
      error="Escolha a planta ou Ainda não sei."
    />,
    undefined,
    true,
    true,
  );
  const area = await screen.findByRole("group", { name: "Plantas" });
  expect(area).toHaveAccessibleDescription("Espere as plantas carregarem.");
  act(() => areaRef.current?.focus());
  expect(area).toHaveFocus();
  answer();
  expect(await screen.findByText("Para continuar, é preciso carregar as plantas.")).toBeInTheDocument();
  expect(area).toHaveAccessibleDescription("Para continuar, é preciso carregar as plantas.");
  expect(screen.queryByText("Escolha a planta ou Ainda não sei.")).not.toBeInTheDocument();
});

it("says that the price is of an expired list", async () => {
  saved = {
    ...saved,
    price_list: { id: "tabela", starts_on: "2027-01-01", ends_on: "2027-01-31", state: "expired", can_remove: false, saved_at: inventado.updated_at },
  };
  renderSignedIn(<Plans />, undefined, true, true);
  const plan = await screen.findByRole("radio", { name: /^2 quartos com suíte/ });
  expect(plan).toHaveAccessibleDescription(/R\$ 596\.000,00 \(tabela vencida em 31\/01\/2027\)/);
  await userEvent.click(plan);
  expect(onPick).toHaveBeenLastCalledWith(
    expect.objectContaining({ price: { price_cents: 59_600_000, expired_on: "2027-01-31" } }),
  );
});
