import { Activity } from "react";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { NuqsTestingAdapter, type OnUrlUpdateFunction } from "nuqs/adapters/testing";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import type { components } from "@/lib/api/schema";
import { currentUserKey } from "@/lib/session";
import { expectFailureAfterDiscarding, heldRequest } from "@/test/late-failure";
import { server } from "@/test/server";
import { broker, flat, list, refuse, renderSignedIn, servePlaces, summary, teamListing } from "../../shared/test-support";
import { categoryLabels, keysOf } from "../../shared/options";
import { PropertiesPage } from "./properties-page";

const { push } = vi.hoisted(() => ({ push: vi.fn() }));
vi.mock("next/navigation", () => ({ useRouter: () => ({ push }) }));

let asked: Record<string, string>[];
let sent: Record<string, unknown>[];

function open(searchParams = "", permissions?: string[], onUrlUpdate?: OnUrlUpdateFunction) {
  return renderSignedIn(
    <NuqsTestingAdapter searchParams={searchParams} onUrlUpdate={onUrlUpdate} hasMemory>
      <PropertiesPage />
      <Toaster />
    </NuqsTestingAdapter>,
    permissions,
  );
}

const main = () => asked.filter(({ per_page }) => per_page === "20");
const lastAsked = () => main().at(-1);
const openFilters = async () => {
  await userEvent.click(screen.getByRole("button", { name: /^Filtros/ }));
  return screen.findByRole("dialog", { name: "Filtros" });
};

afterEach(() => {
  toast.dismiss();
});

beforeEach(() => {
  push.mockReset();
  asked = [];
  sent = [];
  servePlaces();
  server.use(
    http.get("*/api/properties/removed", () => list([])),
    http.get("*/api/properties", ({ request }) => {
      asked.push(Object.fromEntries(new URL(request.url).searchParams));
      return list([summary()]);
    }),
    http.post("*/api/properties", async ({ request }) => {
      sent.push((await request.json()) as Record<string, unknown>);
      return HttpResponse.json({ data: flat }, { status: 201 });
    }),
  );
});

describe("list", () => {
  it("shows each property with one link, and only what is on the market at first", async () => {
    open();
    const table = await screen.findByRole("table", { name: "Imóveis" });
    expect(within(table).getAllByRole("link")).toHaveLength(1);
    expect(within(table).getByRole("link", { name: flat.title })).toHaveAttribute("href", `/imoveis/${flat.id}`);
    for (const text of ["IM-0042", "Setor Bueno", "Goiânia", "R$ 650.000,00", "82 m² · 3 quartos · 2 vagas", "Disponível"]) {
      expect(within(table).getByText(text)).toBeInTheDocument();
    }
    expect(asked).toEqual([{ page: "1", per_page: "20" }]);
    expect(screen.queryByText("1 imóvel encontrado.")).not.toBeInTheDocument();
    await userEvent.type(screen.getByRole("searchbox"), "parque");
    expect(await screen.findByText("1 imóvel encontrado.")).toBeInTheDocument();
  });

  it("leaves the usual situation out of the cards of a phone, and keeps the others", async () => {
    server.use(
      http.get("*/api/properties", () =>
        HttpResponse.json({ data: [summary(), summary({ id: "outro", status: "reserved" })], meta: { page: 1, per_page: 20, total: 2 } }),
      ),
    );
    open();
    const [usual, reserved] = await waitFor(() => {
      const cards = screen.getAllByRole("listitem").filter((item) => item.textContent.includes("IM-0042"));
      expect(cards).toHaveLength(2);
      return cards;
    });
    expect(within(usual).getByText("Disponível")).toHaveClass("sr-only");
    expect(within(reserved).getByText("Reservado")).not.toHaveClass("sr-only");
  });

  it("says at the end of the first list what it leaves out, and shows it", async () => {
    server.use(
      http.get("*/api/properties", ({ request }) => {
        const query = Object.fromEntries(new URL(request.url).searchParams);
        return HttpResponse.json({ data: [summary()], meta: { page: Number(query.page), per_page: 20, total: query.status ? 1 : 21 } });
      }),
    );
    const left = "Os vendidos, alugados e fora do mercado não aparecem aqui.";
    open();
    await screen.findByRole("table", { name: "Imóveis" });
    expect(screen.queryByText(left)).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: /Próxima/ }));
    expect(await screen.findByText(left)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Ver todos" }));
    expect(screen.getByRole("heading", { name: "Lista de imóveis" })).toHaveFocus();
    await waitFor(() => expect(screen.queryByText(left)).not.toBeInTheDocument());
    expect(screen.getByRole("table", { name: "Imóveis" })).toBeInTheDocument();
  });

  it("does not say it of a list that was filtered", async () => {
    open("?finalidade=venda");
    await screen.findByRole("table", { name: "Imóveis" });
    expect(screen.queryByRole("button", { name: "Ver todos" })).not.toBeInTheDocument();
  });

  it("shows the ones that arrived and nobody checked, and says when none is left", async () => {
    server.use(
      http.get("*/api/properties", ({ request }) => {
        const query = Object.fromEntries(new URL(request.url).searchParams);
        asked.push(query);
        return list(query.arrival ? [summary({ is_new_arrival: true })] : [summary()]);
      }),
    );
    const { unmount } = open("?chegada=pendentes");
    expect(await screen.findAllByText("Chegou agora")).toHaveLength(2);
    expect(lastAsked()).toEqual({ arrival: "pending", page: "1", per_page: "20" });
    await userEvent.click(screen.getByRole("button", { name: "Ver todos os imóveis" }));
    expect(screen.getByRole("searchbox")).toHaveFocus();
    await waitFor(() => expect(screen.queryByText("Chegou agora")).not.toBeInTheDocument());
    expect(lastAsked()).toEqual({ page: "1", per_page: "20" });
    unmount();
    server.use(http.get("*/api/properties", () => list([])));
    open("?chegada=pendentes");
    expect(await screen.findByText("Você já conferiu todos.")).toBeInTheDocument();
    expect(screen.queryByText("Nada encontrado com estes filtros")).not.toBeInTheDocument();
  });

  it("shows the smallest version of the cover, without repeating the title", async () => {
    const versions = [320, 640].map((width) => ({ width, height: 240, url: `https://files.example.com/${width}` }));
    const cover = { id: "a", status: "ready" as const, is_cover: true, created_at: flat.created_at, versions };
    server.use(http.get("*/api/properties", () => list([summary({ cover })])));
    open();
    const table = await screen.findByRole("table", { name: "Imóveis" });
    expect(within(table).getByRole("presentation")).toHaveAttribute("src", "https://files.example.com/320");
  });

  it("does not download the covers again when the person comes back to the list", async () => {
    let signature = 0;
    server.use(
      http.get("*/api/properties", () => {
        signature += 1;
        const versions = [{ width: 320, height: 240, url: `https://files.example.com/a?signature=${signature}` }];
        const cover = { id: "a", status: "ready" as const, is_cover: true, created_at: flat.created_at, versions };
        return list([summary({ cover, title: `Leitura ${signature}` })]);
      }),
    );
    const { client } = open();
    const table = await screen.findByRole("table", { name: "Imóveis" });
    await within(table).findByRole("link", { name: "Leitura 1" });
    await act(() => client.invalidateQueries({ queryKey: ["properties", "list"] }));
    await within(table).findByRole("link", { name: "Leitura 2" });
    expect(within(table).getByRole("presentation")).toHaveAttribute("src", "https://files.example.com/a?signature=1");
  });

  it("reads every filter of the address", async () => {
    open(
      "?busca=parque&finalidade=venda&situacao=vendido&autorizacao=vencendo-ou-vencida&categoria=casa-em-condominio&cidade=Goiânia-GO&bairro=Setor Bueno&de=100&ate=200&quartos=3&ordem=menor-preco&pagina=2",
    );
    await screen.findByRole("table");
    expect(asked[0]).toEqual({
      text: "parque",
      purpose: "sale",
      status: "sold",
      authorization: "expiring",
      category: "condominium_house",
      state: "GO",
      city: "Goiânia",
      district: "Setor Bueno",
      price_from: "100",
      price_to: "200",
      bedrooms_from: "3",
      sort: "price_asc",
      page: "2",
      per_page: "20",
    });
    expect(screen.getByRole("button", { name: "Filtros (8)" })).toBeInTheDocument();
  });

  it("forgets a refused search when the page is left", async () => {
    const page = (mode: "visible" | "hidden") => (
      <NuqsTestingAdapter hasMemory>
        <Activity mode={mode}>
          <PropertiesPage />
        </Activity>
      </NuqsTestingAdapter>
    );
    const { rerender } = renderSignedIn(page("visible"));
    await userEvent.type(screen.getByRole("searchbox"), "529.982.247-25");
    await waitFor(() => expect(screen.queryByRole("table")).not.toBeInTheDocument());
    rerender(page("hidden"));
    rerender(page("visible"));
    expect(await screen.findByRole("table")).toBeInTheDocument();
    expect(screen.getByRole("searchbox")).toHaveValue("");
  });

  it("searches by the owner without the text in any address", async () => {
    const bodies: unknown[] = [];
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    server.use(
      http.post("*/api/properties/searches", async ({ request }) => {
        expect(new URL(request.url).search).toBe("");
        bodies.push(await request.json());
        return list([summary()]);
      }),
    );
    const { client } = open("?finalidade=venda", [...broker, "customer:read"], onUrlUpdate);
    expect(screen.queryByRole("searchbox", { name: /proprietário/ })).not.toBeInTheDocument();
    act(() => {
      client.setQueryData(currentUserKey, (user: object | undefined) => user && { ...user, owner_search_enabled: true });
    });
    const search = await screen.findByRole("searchbox", { name: "Buscar por título, bairro, código ou proprietário" });
    await userEvent.type(search, "conceição");
    await waitFor(() => expect(bodies.at(-1)).toEqual({ text: "conceição", purpose: "sale", page: 1, per_page: 20 }));
    expect(search).toHaveValue("conceição");
    expect(asked.some(({ text }) => text)).toBe(false);
    expect(onUrlUpdate.mock.calls.some(([{ queryString }]) => queryString.includes("busca"))).toBe(false);

    const before = bodies.length;
    await userEvent.clear(search);
    await userEvent.type(search, "529.982.247-25");
    expect(await screen.findByText(/Aqui não dá para buscar por CPF ou CNPJ/)).toBeInTheDocument();
    expect(bodies).toHaveLength(before);
  });

  it("keeps the page of a hidden search out of the address, and leaves both with the page", async () => {
    const bodies: Record<string, unknown>[] = [];
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    server.use(
      http.post("*/api/properties/searches", async ({ request }) => {
        const body = (await request.json()) as Record<string, unknown>;
        bodies.push(body);
        return list([summary()], 41, Number(body.page));
      }),
    );
    const page = (mode: "visible" | "hidden") => (
      <NuqsTestingAdapter onUrlUpdate={onUrlUpdate} hasMemory>
        <Activity mode={mode}>
          <PropertiesPage />
        </Activity>
      </NuqsTestingAdapter>
    );
    const { client, rerender } = renderSignedIn(page("visible"), [...broker, "customer:read"]);
    act(() => {
      client.setQueryData(currentUserKey, (user: object | undefined) => user && { ...user, owner_search_enabled: true });
    });
    const search = async () => userEvent.type(await screen.findByRole("searchbox", { name: /proprietário/ }), "conceição");
    await search();
    await waitFor(() => expect(bodies.at(-1)).toMatchObject({ text: "conceição", page: 1 }));
    await userEvent.click(await screen.findByRole("button", { name: /Próxima/ }));
    await waitFor(() => expect(bodies.at(-1)).toMatchObject({ text: "conceição", page: 2 }));
    expect(onUrlUpdate.mock.calls.some(([{ queryString }]) => queryString.includes("pagina"))).toBe(false);

    await userEvent.click(await screen.findByRole("button", { name: /Próxima/ }));
    await waitFor(() => expect(bodies.at(-1)).toMatchObject({ page: 3 }));
    const dialog = await openFilters();
    await userEvent.selectOptions(within(dialog).getByLabelText("Finalidade"), "Venda");
    await waitFor(() => expect(bodies.at(-1)).toMatchObject({ purpose: "sale", page: 1 }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Ver resultados" }));

    asked = [];
    rerender(page("hidden"));
    rerender(page("visible"));
    await waitFor(() => expect(lastAsked()).toEqual({ purpose: "sale", page: "1", per_page: "20" }));
    expect(await screen.findByRole("searchbox")).toHaveValue("");
  });

  it("ignores in the address what the API would refuse", async () => {
    open("?de=200&ate=100&ordem=maior-preco&quartos=9&cidade=Goiânia&bairro=Centro&situacao=outra");
    await screen.findByRole("table");
    expect(asked[0]).toEqual({ page: "1", per_page: "20" });
  });

  it("forgets a city the account has no more", async () => {
    open("?cidade=Anápolis-GO&bairro=Centro");
    await waitFor(() => expect(lastAsked()).toEqual({ page: "1", per_page: "20" }));
    expect(await screen.findByRole("button", { name: "Filtros" })).toBeInTheDocument();
  });

  it("offers price and its order only with a purpose, and clears them when it changes", async () => {
    open("?pagina=3");
    const dialog = await openFilters();
    expect(within(dialog).getByLabelText("Preço de")).toBeDisabled();
    expect(within(dialog).getByLabelText("até")).toHaveAccessibleDescription("Escolha Venda ou Locação para filtrar por preço.");
    await userEvent.selectOptions(within(dialog).getByLabelText("Finalidade"), "Venda");
    await userEvent.type(within(dialog).getByLabelText("Preço de"), "300000");
    await waitFor(() => expect(lastAsked()).toMatchObject({ purpose: "sale", price_from: "30000000", page: "1" }));
    await userEvent.type(within(dialog).getByLabelText("até"), "200000");
    expect(await within(dialog).findByText("O valor final não pode ser menor que o inicial.")).toBeInTheDocument();
    await userEvent.clear(within(dialog).getByLabelText("até"));
    await userEvent.type(within(dialog).getByLabelText("até"), "500000");
    await waitFor(() => expect(lastAsked()).toMatchObject({ price_from: "30000000", price_to: "50000000" }));
    expect(asked.some(({ price_to }) => price_to === "20000000")).toBe(false);
    await userEvent.selectOptions(within(dialog).getByLabelText("Finalidade"), "Locação");
    await waitFor(() => expect(lastAsked()).toEqual({ purpose: "rent", page: "1", per_page: "20" }));
    expect(within(dialog).getByLabelText("Preço de")).toHaveValue("");
    await userEvent.click(within(dialog).getByRole("button", { name: "Ver resultados" }));
    await userEvent.selectOptions(screen.getByLabelText("Ordenar"), "Maior preço");
    await waitFor(() => expect(lastAsked()).toMatchObject({ purpose: "rent", sort: "price_desc" }));
    await userEvent.selectOptions(screen.getByLabelText("Finalidade"), "Todas");
    await waitFor(() => expect(lastAsked()).toEqual({ page: "1", per_page: "20" }));
    expect(within(screen.getByLabelText("Ordenar")).queryByRole("option", { name: "Menor preço" })).not.toBeInTheDocument();
  });

  it("waits for the city to offer its neighborhoods", async () => {
    open();
    const dialog = await openFilters();
    expect(within(dialog).getByLabelText("Bairro")).toBeDisabled();
    expect(within(dialog).getByLabelText("Bairro")).toHaveAccessibleDescription("Escolha a cidade antes.");
    await userEvent.selectOptions(within(dialog).getByLabelText("Cidade"), "Goiânia");
    await userEvent.selectOptions(within(dialog).getByLabelText("Bairro"), "Setor Bueno");
    await waitFor(() => expect(lastAsked()).toMatchObject({ state: "GO", city: "Goiânia", district: "Setor Bueno" }));
    await userEvent.selectOptions(within(dialog).getByLabelText("Cidade"), "São Paulo");
    await waitFor(() => expect(lastAsked()).toEqual({ state: "SP", city: "São Paulo", page: "1", per_page: "20" }));
  });

  it.each(["0042", "42", "350.750", "350.000 29901058325", "529.982.247-25", "529.982", "Bia 529.982.247-25", "11.222.333/0001-81"])(
    "keeps %s out of every address",
    async (text) => {
      const updates = vi.fn<OnUrlUpdateFunction>();
      open("", undefined, updates);
      await screen.findByRole("table");
      const before = asked.length;
      await userEvent.click(screen.getByRole("searchbox"));
      await userEvent.paste(text);
      expect(await screen.findByText("Aqui não dá para buscar por CPF ou CNPJ. Pelo código, digite IM-0042. Por preço, use os Filtros.")).toBeInTheDocument();
      expect(asked).toHaveLength(before);
      expect(updates.mock.calls.every(([{ queryString }]) => !/\d/.test(queryString))).toBe(true);
      expect(screen.queryByRole("table")).not.toBeInTheDocument();
    },
  );
});

it("searches by the code", async () => {
  open();
  await screen.findByRole("table");
  await userEvent.type(screen.getByRole("searchbox"), "IM-0042");
  await waitFor(() => expect(lastAsked()).toMatchObject({ text: "IM-0042" }));
});

describe("in an agency", () => {
  const caio = "0193e0a0-0000-7000-8000-0000000000c1";
  const openIn = (searchParams = "", permissions = broker) =>
    renderSignedIn(
      <NuqsTestingAdapter searchParams={searchParams} hasMemory>
        <PropertiesPage />
      </NuqsTestingAdapter>,
      permissions,
      true,
      false,
      "agency",
    );
  const manager = [...broker, "property:manage"];

  beforeEach(() => {
    server.use(
      http.get("*/api/properties/captors", () => HttpResponse.json({ data: [{ member_id: caio, name: "Caio Exemplo" }] })),
    );
  });

  it.each([
    ["Captador: Caio Exemplo", {}],
    ["Captador: Ninguém", { captor: null }],
    ["Captador: Ana Exemplo (você)", { captor: { name: "Ana Exemplo" }, is_captor: true }],
    ["De Caio Exemplo, como captador", { belongs_to: "captor" as const }],
    ["Seu. Só você, o titular e os administradores veem.", { belongs_to: "captor" as const, is_captor: true }],
  ])("says in each line: %s", async (text, listing) => {
    server.use(http.get("*/api/properties", () => list([summary({ listing: { ...teamListing, ...listing } })])));
    openIn();
    expect(within(await screen.findByRole("table", { name: "Imóveis" })).getByText(text)).toBeInTheDocument();
    expect(screen.queryByText("Pode ser repetido")).not.toBeInTheDocument();
  });

  it("marks the one that may be repeated", async () => {
    server.use(http.get("*/api/properties", () => list([summary({ listing: teamListing, may_be_repeated: true })])));
    openIn("", manager);
    expect(within(await screen.findByRole("table")).getByText("Pode ser repetido")).toBeInTheDocument();
  });

  it("filters by whose it is, by the captor and by what may be repeated", async () => {
    openIn("", manager);
    await screen.findByRole("table");
    const filters = within(await openFilters());
    await userEvent.selectOptions(filters.getByLabelText("De quem"), "Dos corretores");
    await waitFor(() => expect(lastAsked()).toMatchObject({ belongs_to: "captors" }));
    await userEvent.selectOptions(filters.getByLabelText("Captador"), "Caio Exemplo");
    await waitFor(() => expect(lastAsked()).toMatchObject({ belongs_to: "captors", captor: caio }));
    await userEvent.selectOptions(filters.getByLabelText("Pode ser repetido"), "Só os que podem ser repetidos");
    await waitFor(() => expect(lastAsked()).toMatchObject({ captor: caio, may_be_repeated: "true" }));
  });

  it("finds the ones without a captor, for who manages them", async () => {
    openIn("?captador=ninguem&situacao=todas", manager);
    await waitFor(() => expect(lastAsked()).toMatchObject({ without_captor: "true", status: "all" }));
    expect(lastAsked()).not.toHaveProperty("captor");
    const captor = within(await openFilters()).getByLabelText("Captador");
    expect(captor).toHaveDisplayValue("Sem captador");
    await userEvent.selectOptions(captor, "Todos");
    await waitFor(() => expect(lastAsked()).not.toHaveProperty("without_captor"));
  });

  it("does not offer it to a broker, nor asks for it from the address", async () => {
    openIn("?captador=ninguem");
    await screen.findByRole("table");
    await waitFor(() => expect(lastAsked()).toEqual({ page: "1", per_page: "20" }));
    const captor = within(await openFilters()).getByLabelText("Captador");
    expect(within(captor).queryByRole("option", { name: "Sem captador" })).not.toBeInTheDocument();
  });

  it("offers a broker only what may find something, and ignores the rest in the address", async () => {
    openIn(`?de_quem=dos-corretores&repetido=sim&captador=0193e0a0-0000-7000-8000-0000000000ff`);
    await screen.findByRole("table");
    await waitFor(() => expect(lastAsked()).toEqual({ page: "1", per_page: "20" }));
    const filters = within(await openFilters());
    const sides = within(filters.getByLabelText("De quem")).getAllByRole("option");
    expect(sides.map(({ textContent }) => textContent)).toEqual(["Todos", "Da imobiliária", "Meus"]);
    expect(filters.queryByLabelText("Pode ser repetido")).not.toBeInTheDocument();
  });

  it("ignores whose it is in the address of an assistant, who sees only one side", async () => {
    const { client } = openIn("?de_quem=meus");
    await waitFor(() => expect(lastAsked()).toMatchObject({ belongs_to: "mine" }));
    act(() => {
      client.setQueryData(currentUserKey, (user: components["schemas"]["CurrentUserDto"]) => ({
        ...user,
        workspace: { ...user.workspace, role: "assistant" },
      }));
    });
    await waitFor(() => expect(lastAsked()).toEqual({ page: "1", per_page: "20" }));
  });

  it("asks nothing of it in an individual account", async () => {
    const captors = vi.fn();
    server.use(http.get("*/api/properties/captors", () => void captors()));
    open(`?de_quem=meus&captador=${caio}&repetido=sim`, manager);
    await screen.findByRole("table");
    expect(asked[0]).toEqual({ page: "1", per_page: "20" });
    const filters = within(await openFilters());
    expect(filters.queryByLabelText("De quem")).not.toBeInTheDocument();
    expect(filters.queryByLabelText("Captador")).not.toBeInTheDocument();
    expect(captors).not.toHaveBeenCalled();
  });
});

describe("removed properties", () => {
  const link = () => screen.queryByRole("link", { name: "Imóveis removidos" });

  it("are linked for who manages them, also in an empty list", async () => {
    server.use(http.get("*/api/properties", () => list([])));
    open("", [...broker, "property:manage"]);
    await screen.findByText("Nenhum imóvel ainda");
    expect(link()).toHaveAttribute("href", "/imoveis/removidos");
  });

  it("are linked for the others only when there is one to restore", async () => {
    const { unmount } = open();
    await screen.findByRole("table");
    expect(link()).not.toBeInTheDocument();
    unmount();
    server.use(http.get("*/api/properties/removed", () => list([{}], 1)));
    open();
    await waitFor(() => expect(link()).toBeInTheDocument());
  });
});

describe("filters sheet", () => {
  it("applies the price that was just typed", async () => {
    open("?finalidade=venda");
    const dialog = await openFilters();
    await userEvent.type(within(dialog).getByLabelText("Preço de"), "300000");
    await userEvent.click(within(dialog).getByRole("button", { name: "Ver resultados" }));
    await waitFor(() => expect(lastAsked()).toMatchObject({ price_from: "30000000" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("does not close over a mistake in the price", async () => {
    open("?finalidade=venda&de=30000000");
    const dialog = await openFilters();
    const [from, to] = [within(dialog).getByLabelText("Preço de"), within(dialog).getByLabelText("até")];
    const results = within(dialog).getByRole("button", { name: "Ver resultados" });
    await userEvent.type(to, "200000");
    await userEvent.click(results);
    expect(to).toHaveFocus();
    expect(to).toHaveAccessibleDescription("O valor final não pode ser menor que o inicial.");
    await userEvent.type(from, "x");
    await userEvent.click(results);
    expect(from).toHaveFocus();
    expect(dialog).toBeInTheDocument();
  });

  it("says that the cities did not load, and tries again", async () => {
    server.use(http.get("*/api/properties/places", () => refuse(400)));
    open();
    const dialog = await openFilters();
    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("Não foi possível carregar as cidades.");
    servePlaces();
    await userEvent.click(within(alert).getByRole("button", { name: "Tentar novamente" }));
    await waitFor(() => expect(within(dialog).getByLabelText("Cidade")).toHaveFocus());
    expect(within(dialog).getByRole("option", { name: "Goiânia" })).toBeInTheDocument();
    expect(alert).not.toBeInTheDocument();
  });
});

describe("nothing to show", () => {
  const answer = (everything: number) =>
    server.use(
      http.get("*/api/properties", ({ request }) => {
        const query = new URL(request.url).searchParams;
        return list([], query.get("status") === "all" ? everything : 0);
      }),
    );

  it("invites to register the first one", async () => {
    answer(0);
    open();
    expect(await screen.findByText("Nenhum imóvel ainda")).toBeInTheDocument();
    expect(screen.getByText(/cadastrar não publica anúncio\.$/)).toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: "Cadastrar imóvel" })).toHaveLength(2);
  });

  it("says that the default filter hides the others", async () => {
    answer(2);
    const updates = vi.fn<OnUrlUpdateFunction>();
    open("", undefined, updates);
    expect(await screen.findByText("Nenhum imóvel no mercado")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Ver todos" }));
    await waitFor(() => expect(updates.mock.lastCall?.[0].queryString).toBe("?situacao=todas"));
  });

  it("waits for the answer before saying that nothing was found", async () => {
    answer(2);
    open();
    await screen.findByText("Nenhum imóvel no mercado");
    let release = () => {};
    const held = new Promise<void>((resolve) => (release = resolve));
    server.use(
      http.get("*/api/properties", async () => {
        await held;
        return list([summary()]);
      }),
    );
    await userEvent.click(screen.getByRole("button", { name: "Ver todos" }));
    await waitFor(() => expect(screen.queryByText("Nenhum imóvel no mercado")).not.toBeInTheDocument());
    expect(await screen.findByText("Carregando…")).toBeInTheDocument();
    expect(screen.queryByText("Nada encontrado com estes filtros")).not.toBeInTheDocument();
    release();
    expect(await screen.findByRole("table")).toBeInTheDocument();
  });

  it("clears the filters that hide everything", async () => {
    answer(2);
    const updates = vi.fn<OnUrlUpdateFunction>();
    open("?busca=nada&quartos=5", undefined, updates);
    expect(await screen.findByText("Nada encontrado com estes filtros")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Limpar filtros" }));
    await waitFor(() => expect(updates.mock.lastCall?.[0].queryString).toBe(""));
    expect(screen.getByRole("searchbox")).toHaveFocus();
  });

  it("offers to try again when it fails", async () => {
    server.use(http.get("*/api/properties", () => refuse(404)));
    open();
    expect(await screen.findByText("Não foi possível carregar seus imóveis.")).toBeInTheDocument();
    server.use(http.get("*/api/properties", () => list([summary()])));
    await userEvent.click(screen.getByRole("button", { name: "Tentar novamente" }));
    expect(await screen.findByRole("table")).toBeInTheDocument();
  });

  it("does not offer to register in an agency before the API takes it", async () => {
    answer(0);
    renderSignedIn(
      <NuqsTestingAdapter searchParams="?novo=1">
        <PropertiesPage />
      </NuqsTestingAdapter>,
      broker,
      true,
      false,
      "agency",
    );
    expect(await screen.findByText("Os imóveis da imobiliária aparecem aqui.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Cadastrar imóvel" })).not.toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("does not offer to register without property:write", async () => {
    answer(0);
    open("?novo=1", ["property:read"]);
    expect(await screen.findByText("Nenhum imóvel ainda")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Cadastrar imóvel" })).not.toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });
});

describe("registering", () => {
  const sheet = () => screen.findByRole("dialog", { name: "Cadastrar imóvel" });
  // The main button of a step waits for a moment, against a double press.
  const press = async (dialog: HTMLElement, name: string) => {
    await waitFor(() => expect(within(dialog).getByRole("button", { name })).toBeEnabled());
    await userEvent.click(within(dialog).getByRole("button", { name }));
  };
  const save = (dialog: HTMLElement) => press(dialog, "Salvar");
  const next = async (dialog: HTMLElement, title: string) => {
    await press(dialog, "Continuar");
    await waitFor(() => expect(within(dialog).getByRole("heading", { level: 3, name: title })).toHaveFocus());
  };
  const [where, price, sizes] = ["Onde fica", "Preço (opcional)", "Medidas e cômodos (opcional)"];

  // Ends in the second step, which can save.
  async function fillRequired(dialog: HTMLElement, { purpose = "Venda", category = "Apartamento" } = {}) {
    await userEvent.click(within(dialog).getByRole("radio", { name: purpose }));
    await userEvent.click(within(dialog).getByRole("radio", { name: category }));
    await next(dialog, where);
    await userEvent.type(within(dialog).getByLabelText("Estado (UF)"), "GO");
    await userEvent.type(within(dialog).getByLabelText("Cidade"), "Goiânia");
    await userEvent.type(within(dialog).getByLabelText("Bairro"), "Setor Bueno");
  }

  it("shows every step to who presses twice, and saves only what is pressed after the last one is seen", async () => {
    open("?novo=1");
    const dialog = await sheet();
    const main = () => dialog.querySelector<HTMLButtonElement>("[data-slot=form-sheet-footer] button[type=submit]")!;
    await fillRequired(dialog);
    for (const title of [price, sizes]) {
      await waitFor(() => expect(main()).toBeEnabled());
      await userEvent.click(main());
      await waitFor(() => expect(within(dialog).getByRole("heading", { level: 3, name: title })).toHaveFocus());
      await userEvent.click(main());
      await userEvent.type(within(dialog).getByLabelText(title === price ? "Preço de venda" : "Quartos"), "{Enter}");
      expect(within(dialog).getByRole("heading", { level: 3, name: title })).toBeVisible();
      expect(sent).toEqual([]);
    }
    await waitFor(() => expect(main()).toBeEnabled());
    await userEvent.click(main());
    await waitFor(() => expect(sent).toHaveLength(1));
  });

  it("asks only for the five required fields, and goes to the record", async () => {
    open("?novo=1");
    const dialog = await sheet();
    expect(within(dialog).queryByRole("button", { name: "Salvar" })).not.toBeInTheDocument();
    await press(dialog, "Continuar");
    for (const text of ["Escolha a finalidade.", "Escolha a categoria."]) expect(await within(dialog).findByText(text)).toBeVisible();
    // The next step was not seen yet, so nothing is wrong there.
    expect(within(dialog).queryByText("Escolha o estado.")).not.toBeInTheDocument();
    await fillRequired(dialog, { category: "Apartamento" });
    await userEvent.clear(within(dialog).getByLabelText("Bairro"));
    await save(dialog);
    expect(await within(dialog).findByText("Informe o bairro.")).toBeVisible();
    await userEvent.type(within(dialog).getByLabelText("Bairro"), "Setor Bueno");
    expect(within(dialog).getByRole("button", { name: "Salvar" })).toHaveAccessibleDescription(
      "Preço, medidas e cômodos podem vir depois, na ficha do imóvel.",
    );
    await save(dialog);
    await waitFor(() => expect(push).toHaveBeenCalledExactlyOnceWith(`/imoveis/${flat.id}`));
    expect(sent).toEqual([
      {
        action_id: expect.any(String),
        purpose: "sale",
        category: "apartment",
        state: "GO",
        city: "Goiânia",
        district: "Setor Bueno",
        sale_price_cents: null,
      },
    ]);
    expect(await screen.findByText("Imóvel cadastrado: IM-0042.")).toBeInTheDocument();
  });

  it.each([
    ["Imobiliária", "agency"],
    ["Eu, como captador", "captor"],
  ])("asks in an agency who the owner authorized: %s", async (label, belongs_to) => {
    renderSignedIn(
      <NuqsTestingAdapter searchParams="?novo=1" hasMemory>
        <PropertiesPage />
      </NuqsTestingAdapter>,
      broker,
      true,
      false,
      "agency",
      true,
    );
    const dialog = await sheet();
    expect(within(dialog).queryByText(/peça que ele cadastre/)).not.toBeInTheDocument();
    await press(dialog, "Continuar");
    expect(await within(dialog).findByText("Escolha para quem foi a autorização.")).toBeInTheDocument();
    expect(sent).toEqual([]);
    const option = within(dialog).getByRole("radio", { name: new RegExp(`^${label}`) });
    expect(option).toHaveAccessibleDescription(/^O imóvel é /);
    await userEvent.click(option);
    // What was chosen no longer has its message, before anything is checked again.
    await waitFor(() => expect(within(dialog).queryByText("Escolha para quem foi a autorização.")).not.toBeInTheDocument());
    await fillRequired(dialog);
    await save(dialog);
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]).toMatchObject({ belongs_to, purpose: "sale" });
  });

  it("tells who manages how to register in the name of a broker", async () => {
    renderSignedIn(
      <NuqsTestingAdapter searchParams="?novo=1" hasMemory>
        <PropertiesPage />
      </NuqsTestingAdapter>,
      [...broker, "property:manage"],
      true,
      false,
      "agency",
      true,
    );
    expect(
      within(await sheet()).getByRole("radiogroup", { name: "Para quem o proprietário deu a autorização?" }),
    ).toHaveAccessibleDescription("Para registrar no nome de um corretor, peça que ele cadastre.");
  });

  it("sends only what the purpose and the category have, and gives back what was typed", async () => {
    open("?novo=1");
    const dialog = await sheet();
    await fillRequired(dialog, { purpose: "Venda e locação" });
    await next(dialog, price);
    await userEvent.type(within(dialog).getByLabelText("Preço de venda"), "650000");
    await userEvent.type(within(dialog).getByLabelText("Aluguel por mês"), "2500");
    await next(dialog, sizes);
    await userEvent.type(within(dialog).getByLabelText("Área total (m²)"), "95,5");
    await userEvent.type(within(dialog).getByLabelText("Quartos"), "3");
    for (let step = 0; step < 3; step += 1) await press(dialog, "Voltar");
    expect(within(dialog).getByRole("heading", { level: 3, name: "O imóvel" })).toHaveFocus();
    await userEvent.click(within(dialog).getByRole("radio", { name: "Fazenda" }));
    await userEvent.click(within(dialog).getByRole("radio", { name: "Locação" }));
    expect(within(dialog).queryByLabelText("Preço de venda")).not.toBeInTheDocument();
    expect(within(dialog).getByLabelText("Área do terreno (hectares)")).toHaveValue("");
    await userEvent.click(within(dialog).getByRole("radio", { name: "Lote" }));
    expect(within(dialog).queryByLabelText("Quartos")).not.toBeInTheDocument();
    await next(dialog, where);
    expect(within(dialog).getByLabelText("Bairro")).toHaveValue("Setor Bueno");
    await save(dialog);
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]).toMatchObject({ purpose: "rent", category: "lot", total_area: "95.5", rent_cents: 250_000 });
    expect(Object.keys(sent[0])).not.toEqual(expect.arrayContaining(["bedrooms"]));
    expect(sent[0]).not.toHaveProperty("sale_price_cents");
  });

  it("brings back what was typed when the category returns", async () => {
    open("?novo=1");
    const dialog = await sheet();
    await fillRequired(dialog, { category: "Casa" });
    await next(dialog, price);
    await next(dialog, sizes);
    await userEvent.type(within(dialog).getByLabelText("Quartos"), "4");
    for (let step = 0; step < 3; step += 1) await press(dialog, "Voltar");
    await userEvent.click(within(dialog).getByRole("radio", { name: "Terreno" }));
    await userEvent.click(within(dialog).getByRole("radio", { name: "Casa" }));
    expect(within(dialog).getByLabelText("Quartos")).toHaveValue("4");
  });

  it("opens the step of the mistake, with the focus on it", async () => {
    open("?novo=1");
    const dialog = await sheet();
    await fillRequired(dialog);
    await next(dialog, price);
    await next(dialog, sizes);
    await userEvent.type(within(dialog).getByLabelText("Quartos"), "1");
    await userEvent.type(within(dialog).getByLabelText("Suítes"), "2");
    await userEvent.type(within(dialog).getByLabelText("Área privativa (m²)"), "82.5");
    await press(dialog, "Voltar");
    await press(dialog, "Voltar");
    await save(dialog);
    expect(await within(dialog).findByText("As suítes não podem passar do número de quartos.")).toBeVisible();
    expect(within(dialog).getByText("Informe a área, como 82,5.")).toBeVisible();
    expect(within(dialog).getByLabelText("Área privativa (m²)")).toHaveFocus();
    expect(within(dialog).getByText("Etapa 4 de 4")).toBeInTheDocument();
    expect(sent).toEqual([]);
  });

  it("has every category in a block with its own icon, in the groups of the filter", async () => {
    open("?novo=1");
    const blocks = within(await sheet()).getByRole("radiogroup", { name: "Categoria" });
    expect(within(blocks).getAllByRole("group").map((group) => within(group).getAllByRole("radio").length)).toEqual([8, 4, 2, 3]);
    expect(within(blocks).getByRole("group", { name: "Rural" })).toBeInTheDocument();
    const icons = [...blocks.querySelectorAll("svg")].map((icon) => icon.innerHTML);
    expect(new Set(icons).size).toBe(17);
    expect(within(blocks).queryByRole("radio", { checked: true })).not.toBeInTheDocument();
    // What is sent is what the list used to send.
    const values = within(blocks).getAllByRole<HTMLInputElement>("radio").map(({ value }) => value);
    expect(values.toSorted()).toEqual(keysOf(categoryLabels).toSorted());
  });

  it("opens the step of a refused block, with the focus on the chosen one", async () => {
    server.use(http.post("*/api/properties", () => refuse(422, "Escolha outra categoria.", "category", "validation_error")));
    open("?novo=1");
    const dialog = await sheet();
    await fillRequired(dialog, { category: "Sobrado" });
    await save(dialog);
    expect(await within(dialog).findByText("Escolha outra categoria.")).toBeVisible();
    expect(within(dialog).getByText("Etapa 1 de 4")).toBeInTheDocument();
    expect(within(dialog).getByRole("radio", { name: "Sobrado" })).toHaveFocus();
    expect(within(dialog).getByRole("radio", { name: "Sobrado" })).toBeChecked();
  });

  it("takes the focus to the group that was not answered", async () => {
    open("?novo=1");
    const dialog = await sheet();
    await userEvent.click(within(dialog).getByRole("radio", { name: "Venda" }));
    await press(dialog, "Continuar");
    await waitFor(() => expect(within(dialog).getByRole("radio", { name: "Apartamento" })).toHaveFocus());
    expect(within(dialog).getByRole("radiogroup", { name: "Categoria" })).toHaveAccessibleDescription("Escolha a categoria.");
    expect(within(dialog).getByRole("radiogroup", { name: "Finalidade" })).toBeValid();
    await userEvent.click(within(dialog).getByRole("radio", { name: "Sobrado" }));
    await waitFor(() => expect(within(dialog).queryByText("Escolha a categoria.")).not.toBeInTheDocument());
  });

  it("counts with the buttons and with what is typed, and tells nothing from none", async () => {
    open("?novo=1");
    const dialog = await sheet();
    await fillRequired(dialog);
    await next(dialog, price);
    await next(dialog, sizes);
    const field = within(dialog).getByLabelText("Quartos");
    const less = within(dialog).getByRole("button", { name: "Um quarto a menos" });
    expect(less).toHaveAttribute("aria-disabled", "true");
    await press(dialog, "Um quarto a mais");
    await press(dialog, "Um quarto a mais");
    expect(field).toHaveValue("2");
    expect(within(dialog).getByText("Quartos: 2")).toBeInTheDocument();
    await userEvent.clear(field);
    await userEvent.type(field, "4");
    await press(dialog, "Um quarto a menos");
    expect(field).toHaveValue("3");
    await press(dialog, "Uma vaga a mais");
    await press(dialog, "Uma vaga a menos");
    expect(within(dialog).getByLabelText("Vagas")).toHaveValue("0");
    await press(dialog, "Um banheiro a mais");
    await press(dialog, "Um banheiro a menos");
    await press(dialog, "Um banheiro a menos");
    expect(within(dialog).getByLabelText("Banheiros")).toHaveValue("");
    // What is not a number is not thrown away by a tap.
    await userEvent.type(within(dialog).getByLabelText("Suítes"), "x");
    await press(dialog, "Uma suíte a mais");
    expect(within(dialog).getByLabelText("Suítes")).toHaveValue("x");
    await userEvent.clear(within(dialog).getByLabelText("Suítes"));
    await save(dialog);
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]).toMatchObject({ bedrooms: 3, parking_spaces: 0 });
    expect(sent[0]).not.toHaveProperty("bathrooms");
  });

  it("goes on with Enter, and saves with it only in the last step", async () => {
    open("?novo=1");
    const dialog = await sheet();
    const isReady = () => waitFor(() => expect(dialog.querySelector("[data-slot=form-sheet-footer] button[type=submit]")).toBeEnabled());
    await fillRequired(dialog);
    await isReady();
    await userEvent.type(within(dialog).getByLabelText("Bairro"), "{Enter}");
    await waitFor(() => expect(within(dialog).getByRole("heading", { level: 3, name: price })).toHaveFocus());
    await isReady();
    await userEvent.type(within(dialog).getByLabelText("Preço de venda"), "650000{Enter}");
    await waitFor(() => expect(within(dialog).getByRole("heading", { level: 3, name: sizes })).toHaveFocus());
    expect(sent).toEqual([]);
    await isReady();
    await userEvent.type(within(dialog).getByLabelText("Quartos"), "3{Enter}");
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]).toMatchObject({ sale_price_cents: 65_000_000, bedrooms: 3 });
  });

  it("repeats the same action after a lost answer, and shows a refusal in its field", async () => {
    let answers = 0;
    server.use(
      http.post("*/api/properties", async ({ request }) => {
        sent.push((await request.json()) as Record<string, unknown>);
        answers += 1;
        if (answers === 1) return refuse(500);
        return refuse(422, "Informe um valor maior que zero, até R$ 999.999.999,99.", "sale_price_cents", "validation_error");
      }),
    );
    open("?novo=1");
    const dialog = await sheet();
    await fillRequired(dialog);
    const before = main().length;
    await save(dialog);
    expect((await within(dialog).findByRole("alert")).textContent).toBe(
      "Não deu para confirmar se o imóvel foi cadastrado. Toque de novo em Salvar, sem mudar nada: ele não será cadastrado duas vezes.",
    );
    await waitFor(() => expect(main().length).toBeGreaterThan(before));
    await save(dialog);
    expect(await within(dialog).findByText("Informe um valor maior que zero, até R$ 999.999.999,99.")).toBeVisible();
    expect(within(dialog).getByLabelText("Preço de venda")).toHaveFocus();
    expect(within(dialog).queryByText(/Não deu para confirmar/)).not.toBeInTheDocument();
    expect(sent[0].action_id).toBe(sent[1].action_id);
    // For the page that takes the sheet away: the refusal says nothing of the first try.
    const said = `O envio de “Cadastrar imóvel” pode ter sido salvo. Confira em Imóveis antes de salvar de novo.`;
    expect(dialog.querySelector("[data-unconfirmed]")).toHaveAttribute("data-unconfirmed", said);
  });

  it("registers another one when something changed after a lost answer", async () => {
    server.use(
      http.post("*/api/properties", async ({ request }) => {
        sent.push((await request.json()) as Record<string, unknown>);
        return sent.length < 3 ? refuse(500) : HttpResponse.json({ data: flat }, { status: 201 });
      }),
    );
    open("?novo=1");
    const dialog = await sheet();
    await fillRequired(dialog);
    await save(dialog);
    await within(dialog).findByRole("alert");
    await save(dialog);
    await waitFor(() => expect(sent).toHaveLength(2));
    await within(dialog).findByRole("alert");
    await userEvent.type(within(dialog).getByLabelText("Bairro"), " 2");
    await save(dialog);
    await waitFor(() => expect(sent).toHaveLength(3));
    const ids = sent.map(({ action_id }) => action_id);
    expect(ids[1]).toBe(ids[0]);
    expect(ids[2]).not.toBe(ids[0]);
  });

  describe("in an account with one city", () => {
    const place = { state: "GO", city: "Goiânia", districts: ["Centro"] };
    const serveOne = (wait?: Promise<void>) =>
      server.use(
        http.get("*/api/properties/places", async () => {
          await wait;
          return HttpResponse.json({ data: [place] });
        }),
      );

    it("comes with it, free to change, and closes without asking", async () => {
      serveOne();
      open("?novo=1");
      const dialog = await sheet();
      await waitFor(() => expect(within(dialog).getByLabelText("Cidade")).toHaveValue("Goiânia"));
      expect(within(dialog).getByLabelText("Estado (UF)")).toHaveValue("GO");
      await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));
      await waitFor(() => expect(dialog).not.toBeInTheDocument());
      expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    });

    it("sends what was put in its place", async () => {
      serveOne();
      open("?novo=1");
      const dialog = await sheet();
      const city = within(dialog).getByLabelText("Cidade");
      await waitFor(() => expect(city).toHaveValue("Goiânia"));
      await fillRequired(dialog);
      await userEvent.clear(city);
      await userEvent.type(city, "Anápolis");
      await save(dialog);
      await waitFor(() => expect(sent).toHaveLength(1));
      expect(sent[0]).toMatchObject({ state: "GO", city: "Anápolis" });
    });

    it("does not touch what was already chosen when it arrives late", async () => {
      let arrive = () => {};
      serveOne(new Promise((resolve) => (arrive = resolve)));
      const { client } = open("?novo=1");
      const dialog = await sheet();
      await userEvent.click(within(dialog).getByRole("radio", { name: "Venda" }));
      await userEvent.click(within(dialog).getByRole("radio", { name: "Casa" }));
      await next(dialog, where);
      await userEvent.type(within(dialog).getByLabelText("Estado (UF)"), "SP");
      arrive();
      await waitFor(() => expect(client.isFetching()).toBe(0));
      expect(within(dialog).getByLabelText("Estado (UF)")).toHaveValue("SP");
      expect(within(dialog).getByLabelText("Cidade")).toHaveValue("");
    });
  });

  it("offers the cities and the neighborhoods already used", async () => {
    open("?novo=1");
    const dialog = await sheet();
    const options = (label: string) => {
      const id = within(dialog).getByLabelText(label).getAttribute("list") ?? "";
      return [...(document.getElementById(id)?.children ?? [])].map((option) => option.getAttribute("value"));
    };
    await userEvent.click(within(dialog).getByRole("radio", { name: "Venda" }));
    await userEvent.click(within(dialog).getByRole("radio", { name: "Casa" }));
    await next(dialog, where);
    const city = within(dialog).getByLabelText("Cidade");
    const cities = () => within(dialog).queryAllByRole("option").map((option) => option.textContent?.trim());
    await userEvent.click(city);
    await waitFor(() => expect(cities()).toEqual(["Goiânia GO", "São Paulo SP"]));
    await userEvent.type(within(dialog).getByLabelText("Estado (UF)"), "GO");
    await userEvent.click(city);
    await waitFor(() => expect(cities().slice(0, 2)).toEqual(["Goiânia", "Abadia de Goiás"]));
    await userEvent.type(within(dialog).getByLabelText("Cidade"), "goiania");
    expect(options("Bairro")).toEqual(["Centro", "Setor Bueno"]);
  });

  it("says in a notice that it may have been saved, after being discarded", async () => {
    const { release, fail } = heldRequest();
    server.use(http.post("*/api/properties", fail));
    open("?novo=1");
    const dialog = await sheet();
    await fillRequired(dialog);
    await expectFailureAfterDiscarding(dialog, {
      title: "Cadastrar imóvel",
      release,
      unconfirmed: "O envio de “Cadastrar imóvel” pode ter sido salvo. Confira em Imóveis antes de salvar de novo.",
    });
  });
});
