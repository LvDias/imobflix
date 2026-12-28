import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { beforeEach, expect, it, onTestFinished, vi } from "vitest";
import { server } from "@/test/server";
import { card, refuse, renderCatalogue } from "../../shared/test-support";
import { ListPage } from "./list-page";

vi.mock("next/navigation", () => ({ useRouter: () => ({ push: vi.fn() }) }));

const goiania = { name: "Goiânia", state: "GO" };
const trindade = { name: "Trindade", state: "GO" };
let asked: Record<string, string>[];
let address: Record<string, string>;

function serve({ cities = [goiania, trindade], total = 1, has_more = false, data = [card()] } = {}) {
  server.use(
    http.get("*/api/catalogue/places", ({ request }) => {
      const hasCity = new URL(request.url).searchParams.has("city");
      return HttpResponse.json({
        data: {
          cities,
          first_city: cities[0] ?? null,
          categories: hasCity ? ["apartment", "house"] : [],
          districts: hasCity ? ["Setor Inventado"] : [],
        },
      });
    }),
    http.get("*/api/catalogue/offers", ({ request }) => {
      asked.push(Object.fromEntries(new URL(request.url).searchParams));
      return HttpResponse.json({ data, meta: { page: 1, per_page: 12, total, has_more } });
    }),
  );
}

const open = (searchParams: Record<string, string> = {}, permissions?: string[]) =>
  renderCatalogue(
    <NuqsTestingAdapter
      searchParams={searchParams}
      onUrlUpdate={({ searchParams: next }) => {
        address = Object.fromEntries(next);
      }}
      hasMemory
    >
      <ListPage />
    </NuqsTestingAdapter>,
    { permissions },
  );

beforeEach(() => {
  asked = [];
  address = {};
  serve();
});

it("starts with the first city, and shows who captured each property", async () => {
  open();
  const link = await screen.findByRole("link", { name: /R\$\s650\.000\s*Apartamento de 3 quartos, Setor Inventado\s*Setor Inventado, Goiânia/ });
  expect(link).toHaveAttribute("href", "/imoveis/catalogo/0193e0a0-0000-7000-8000-0000000000d1");
  expect(link).toHaveAccessibleName(/120 m² · 3 quartos · 2 vagas\s*De Ana Exemplo · CRECI-GO\s00000/);
  expect(asked).toEqual([{ state: "GO", city: "Goiânia", page: "1" }]);
  expect(screen.getByLabelText("Cidade")).toHaveValue("Goiânia-GO");
  expect(await screen.findByText("1 imóvel encontrado.")).toBeInTheDocument();
});

it("asks for what the address says, and leaves out what the city does not have", async () => {
  open({
    cidade: "Goiânia-GO",
    tipo: "fazenda",
    bairro: "Outro",
    "preco-de": "300000",
    "preco-ate": "100",
    quartos: "3",
    vagas: "9",
    ordem: "maior-area",
    pagina: "99",
  });
  await screen.findAllByRole("link");
  expect(asked).toEqual([{ state: "GO", city: "Goiânia", min_price_cents: "30000000", min_bedrooms: "3", page: "1" }]);
});

it("the filters of the sheet are asked for once, together", async () => {
  open();
  await screen.findAllByRole("link");
  await userEvent.click(screen.getByRole("button", { name: "Filtros" }));
  const sheet = within(await screen.findByRole("dialog", { name: "Filtros" }));
  await sheet.findByRole("option", { name: "Apartamento" });
  await userEvent.selectOptions(sheet.getByLabelText("Tipo"), "Apartamento");
  await userEvent.selectOptions(sheet.getByLabelText("Bairro"), "Setor Inventado");
  await userEvent.type(sheet.getByLabelText("Preço de"), "300000");
  await userEvent.selectOptions(sheet.getByLabelText("Vagas"), "2 ou mais");
  expect(asked).toHaveLength(1);
  await userEvent.click(sheet.getByRole("button", { name: "Ver resultados" }));
  await waitFor(() => expect(asked).toHaveLength(2));
  expect(asked[1]).toEqual({
    state: "GO",
    city: "Goiânia",
    category: "apartment",
    district: "Setor Inventado",
    min_price_cents: "30000000",
    min_parking_spaces: "2",
    page: "1",
  });
  expect(address).toEqual({ tipo: "apartamento", bairro: "Setor Inventado", "preco-de": "300000", vagas: "2" });
  await waitFor(() => expect(screen.getByRole("button", { name: "Filtros (4)" })).toHaveFocus());
});

it("both prices ask once, when the two fields are left, and not at each number nor from one to the other", async () => {
  open();
  await screen.findAllByRole("link");
  await userEvent.type(screen.getByLabelText("Preço de"), "300000");
  await userEvent.tab();
  expect(screen.getByLabelText("até")).toHaveFocus();
  await userEvent.type(screen.getByLabelText("até"), "500000");
  // A reading asked for by the first field would be on its way by now.
  await new Promise((resolve) => setTimeout(resolve, 100));
  expect(asked).toHaveLength(1);
  await userEvent.tab();
  await waitFor(() => expect(asked).toHaveLength(2));
  expect(asked[1]).toMatchObject({ min_price_cents: "30000000", max_price_cents: "50000000" });
});

it("another city clears the type and the district", async () => {
  open({ tipo: "apartamento", bairro: "Setor Inventado", quartos: "2" });
  await waitFor(() => expect(asked).toHaveLength(1));
  await userEvent.selectOptions(screen.getByLabelText("Cidade"), "Trindade (GO)");
  await waitFor(() => expect(asked).toHaveLength(2));
  expect(asked[1]).toEqual({ state: "GO", city: "Trindade", min_bedrooms: "2", page: "1" });
  expect(screen.getByLabelText("Cidade")).toHaveFocus();
});

it("the area only sorts one type", async () => {
  open();
  await screen.findAllByRole("link");
  expect(screen.getByRole("option", { name: "Maior área" })).toBeDisabled();
  expect(screen.getByText("Escolha um tipo para ordenar por área.")).toBeInTheDocument();
});

it("coming back to the window reads no page again", async () => {
  open();
  await screen.findAllByRole("link");
  window.dispatchEvent(new Event("visibilitychange"));
  await new Promise((resolve) => setTimeout(resolve, 50));
  expect(asked).toHaveLength(1);
});

it("the last page says that a search shows up to 120, and a new page takes the focus to its title", async () => {
  serve({ total: 120, has_more: true });
  open({ pagina: "9" });
  expect(await screen.findByText("Mais de 120 imóveis encontrados.")).toBeInTheDocument();
  expect(screen.queryByText(/Mostramos até/)).not.toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: "Próxima" }));
  expect(await screen.findByText("Mostramos até 120 imóveis por busca. Use os filtros para chegar aos outros.")).toBeInTheDocument();
  expect(screen.getByRole("heading", { level: 3, name: "Imóveis encontrados" })).toHaveFocus();
});

it("a city of an old link that has nothing asks for no list", async () => {
  open({ cidade: "Anápolis-GO" });
  expect(await screen.findByText("Nada em Anápolis agora.")).toBeInTheDocument();
  expect(screen.getByLabelText("Cidade")).toBeInTheDocument();
  expect(asked).toEqual([]);
});

it("the empty catalogue invites only who may offer", async () => {
  serve({ cities: [] });
  const { unmount } = open();
  expect(await screen.findByText("O catálogo ainda está vazio")).toBeInTheDocument();
  expect(screen.getByRole("link", { name: "Pôr um imóvel" })).toHaveAttribute("href", "/imoveis/catalogo/meus");
  unmount();
  open({}, ["property:read"]);
  expect(await screen.findByText("O catálogo ainda está vazio")).toBeInTheDocument();
  expect(screen.queryByRole("link", { name: "Pôr um imóvel" })).not.toBeInTheDocument();
});

it("clearing the filters keeps the city", async () => {
  serve({ total: 0, data: [] });
  open({ cidade: "Trindade-GO", quartos: "4" });
  await userEvent.click(await screen.findByRole("button", { name: "Limpar filtros" }));
  await waitFor(() => expect(address).toEqual({ cidade: "Trindade-GO" }));
  expect(await screen.findByText("Nada em Trindade agora.")).toBeInTheDocument();
});

it.each([
  ["rate_limited", "30", "Muitas tentativas. Tente de novo em 1 minuto.", 1],
  ["daily_limit_reached", "3600", "Você chegou ao limite de consultas de hoje. O catálogo volta amanhã.", 0],
])("says the limit %s, and offers to try again only when it helps", async (code, seconds, text, buttons) => {
  server.use(http.get("*/api/catalogue/offers", () => refuse(429, code, "Limite", { "Retry-After": seconds })));
  open();
  expect(await screen.findByText(text)).toBeInTheDocument();
  expect(screen.queryAllByRole("button", { name: "Tentar novamente" })).toHaveLength(buttons);
});

it("a tab left open overnight offers to try again when the wait has passed", async () => {
  vi.useFakeTimers({ toFake: ["Date"], now: new Date("2026-12-27T23:00:00Z") });
  onTestFinished(() => void vi.useRealTimers());
  server.use(http.get("*/api/catalogue/offers", () => refuse(429, "daily_limit_reached", "Limite", { "Retry-After": "14400" })));
  open();
  expect(await screen.findByText("Você chegou ao limite de consultas de hoje. O catálogo volta amanhã.")).toBeInTheDocument();
  vi.setSystemTime(new Date("2026-12-28T02:59:00Z"));
  fireEvent(document, new Event("visibilitychange"));
  expect(screen.queryByRole("button", { name: "Tentar novamente" })).not.toBeInTheDocument();
  vi.setSystemTime(new Date("2026-12-28T11:00:00Z"));
  fireEvent(document, new Event("visibilitychange"));
  serve();
  await userEvent.click(await screen.findByRole("button", { name: "Tentar novamente" }));
  expect(await screen.findByText("1 imóvel encontrado.")).toBeInTheDocument();
});
