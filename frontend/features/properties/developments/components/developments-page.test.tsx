import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { DevelopmentsOnly } from "@/components/shared/page-permission";
import { Toaster } from "@/components/ui/sonner";
import { server } from "@/test/server";
import { PropertyAreas } from "../../shared/components/property-areas";
import { broker, list, places, refuse, renderSignedIn } from "../../shared/test-support";
import { developmentSummary, inventado } from "../test-support";
import { DevelopmentsPage } from "./developments-page";

const { push } = vi.hoisted(() => ({ push: vi.fn() }));
vi.mock("next/navigation", () => ({ useRouter: () => ({ push }) }));

let asked: Record<string, string>[];
let sent: Record<string, unknown>[];

const open = (searchParams = "", permissions = broker) =>
  renderSignedIn(
    <NuqsTestingAdapter searchParams={searchParams} hasMemory>
      <DevelopmentsPage />
      <Toaster />
    </NuqsTestingAdapter>,
    permissions,
    true,
    true,
  );

beforeEach(() => {
  push.mockReset();
  asked = [];
  sent = [];
  server.use(
    http.get("*/api/developments/places", () => HttpResponse.json({ data: places })),
    http.get("*/api/developments/removed", () => list([])),
    http.get("*/api/developers", () => list([inventado.developer])),
    http.get("*/api/developments", ({ request }) => {
      asked.push(Object.fromEntries(new URL(request.url).searchParams));
      return list([developmentSummary()]);
    }),
    http.post("*/api/developments", async ({ request }) => {
      sent.push((await request.json()) as Record<string, unknown>);
      return HttpResponse.json({ data: inventado }, { status: 201 });
    }),
  );
});

describe("areas of Imóveis", () => {
  it("appear only with the key of the developments", () => {
    const { unmount } = renderSignedIn(<PropertyAreas active="developments" />, broker, true, true);
    expect(screen.getByRole("link", { name: "Empreendimentos" })).toHaveAttribute("aria-current", "page");
    expect(screen.getByRole("link", { name: "Imóveis" })).toHaveAttribute("href", "/imoveis");
    unmount();
    renderSignedIn(
      <>
        <PropertyAreas active="properties" />
        <DevelopmentsOnly>Conteúdo</DevelopmentsOnly>
      </>,
    );
    expect(screen.queryByRole("link", { name: "Empreendimentos" })).not.toBeInTheDocument();
    expect(screen.queryByText("Conteúdo")).not.toBeInTheDocument();
  });
});

it("does not download the covers again when the person comes back to the list", async () => {
  let signature = 0;
  server.use(
    http.get("*/api/developments", () => {
      signature += 1;
      const versions = [{ width: 640, height: 360, url: `https://files.example.com/a?signature=${signature}` }];
      const cover = { id: "a", status: "ready" as const, is_cover: true, created_at: inventado.created_at, versions };
      return list([developmentSummary({ cover, name: `Leitura ${signature}` })]);
    }),
  );
  const { client } = open();
  await screen.findByRole("link", { name: "Leitura 1" });
  await act(() => client.invalidateQueries({ queryKey: ["properties", "developments", "list"] }));
  await screen.findByRole("link", { name: "Leitura 2" });
  expect(screen.getByRole("presentation")).toHaveAttribute("src", "https://files.example.com/a?signature=1");
});

describe("list", () => {
  it("shows each development as one link, with what is known", async () => {
    server.use(
      http.get("*/api/developments", () =>
        list([
          developmentSummary({ price_list_state: "expired" }),
          developmentSummary({
            id: "outro",
            name: "Loteamento Fictício",
            works: null,
            delivery_month: null,
            area_range: null,
            bedrooms_range: null,
            lowest_price_cents: null,
          }),
        ]),
      ),
    );
    open();
    const card = (await screen.findByRole("link", { name: inventado.name })).closest("li")!;
    for (const text of [
      "Construtora Exemplo",
      "Em obras · Entrega em 12/2028",
      "65 a 116 m² · 2 a 4 quartos",
      "a partir de R$ 596.000,00",
      "Tabela vencida",
    ]) {
      expect(within(card).getByText(text)).toBeInTheDocument();
    }
    const other = screen.getByRole("link", { name: "Loteamento Fictício" }).closest("li")!;
    expect(within(other).getByText("Preço não informado")).toBeInTheDocument();
    expect(within(other).queryByText("Tabela vencida")).not.toBeInTheDocument();
  });

  it("asks for the filters of the address, and says that bedrooms and price are of one floor plan", async () => {
    open("obra=pronto&quartos=2&de=50000000&ate=100&ordem=menor-preco");
    await screen.findByRole("link", { name: inventado.name });
    expect(asked[0]).toEqual({
      page: "1",
      per_page: "20",
      works: "ready",
      bedrooms_from: "2",
      price_from: "50000000",
      sort: "price_asc",
    });
    expect(screen.getByText("Quartos e preço valem para a mesma planta.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Filtros (3)" })).toBeInTheDocument();
  });

  it("does not search by a CPF", async () => {
    open();
    await screen.findByRole("link", { name: inventado.name });
    const before = asked.length;
    await userEvent.type(screen.getByRole("searchbox"), "111.444.777-35{Enter}");
    expect(await screen.findByText("Aqui não dá para buscar por CPF ou CNPJ.")).toBeInTheDocument();
    expect(asked).toHaveLength(before);
  });

  it("says that there is none, and offers to register only to who may", async () => {
    server.use(http.get("*/api/developments", () => list([])));
    open("", ["property:read"]);
    expect(await screen.findByText("Nenhum empreendimento ainda")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Cadastrar empreendimento" })).not.toBeInTheDocument();
  });

  it("says that it failed, and tries again", async () => {
    server.use(http.get("*/api/developments", () => refuse(400), { once: true }));
    open();
    expect(await screen.findByText("Não foi possível carregar os empreendimentos.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Tentar novamente" }));
    expect(await screen.findByRole("link", { name: inventado.name })).toBeInTheDocument();
  });
});

describe("registering", () => {
  async function fill() {
    const dialog = await screen.findByRole("dialog", { name: "Cadastrar empreendimento" });
    const field = (name: string) => within(dialog).getByLabelText(name);
    await userEvent.type(field("Nome do empreendimento"), " Residencial Inventado ");
    await userEvent.type(field("Construtora"), "Construtora Exemplo");
    await userEvent.selectOptions(field("Categoria principal"), "Apartamento");
    await userEvent.selectOptions(field("Estado (UF)"), "GO");
    await userEvent.type(field("Cidade"), "Goiânia");
    await userEvent.type(field("Bairro"), "Setor Bueno");
    return dialog;
  }

  it("asks for what is required, and goes to the new record", async () => {
    open("novo=1");
    const dialog = await screen.findByRole("dialog", { name: "Cadastrar empreendimento" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    for (const message of ["Informe o nome.", "Informe a construtora.", "Escolha a categoria."]) {
      expect(await within(dialog).findByText(message)).toBeInTheDocument();
    }
    expect(sent).toEqual([]);
    await fill();
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(push).toHaveBeenCalledWith(`/imoveis/empreendimentos/${inventado.id}`));
    expect(sent).toEqual([
      {
        action_id: expect.any(String),
        name: "Residencial Inventado",
        developer_name: "Construtora Exemplo",
        category: "apartment",
        state: "GO",
        city: "Goiânia",
        district: "Setor Bueno",
      },
    ]);
  });

  it("registers another one only when something changed after a lost answer", async () => {
    server.use(
      http.post("*/api/developments", async ({ request }) => {
        sent.push((await request.json()) as Record<string, unknown>);
        return refuse(500);
      }),
    );
    open("novo=1");
    const dialog = await fill();
    const before = asked.length;
    for (const count of [1, 2, 3]) {
      if (count === 3) await userEvent.type(within(dialog).getByLabelText("Bairro"), " 2");
      await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
      await waitFor(() => expect(sent).toHaveLength(count));
      expect((await within(dialog).findByRole("alert")).textContent).toBe(
        "Não deu para confirmar se o empreendimento foi cadastrado. Toque de novo em Salvar, sem mudar nada: ele não será cadastrado duas vezes.",
      );
    }
    await waitFor(() => expect(asked.length).toBeGreaterThan(before));
    const ids = sent.map(({ action_id }) => action_id);
    expect(ids[1]).toBe(ids[0]);
    expect(ids[2]).not.toBe(ids[0]);
  });

  it("asks before registering the same name in the same city, and again when the name changes", async () => {
    server.use(
      http.post("*/api/developments", async ({ request }) => {
        const body = (await request.json()) as Record<string, unknown>;
        sent.push(body);
        if (body.accepts_same_name) return HttpResponse.json({ data: inventado }, { status: 201 });
        const development = {
          id: "antigo",
          name: "Residencial Inventado",
          developer_name: "Construtora Exemplo",
          district: "Setor Bueno",
        };
        return HttpResponse.json(
          { error: { code: "same_name", field: null, message: "Já existe.", development } },
          { status: 409 },
        );
      }),
    );
    open("novo=1");
    const dialog = await fill();
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    const question = await within(dialog).findByRole("group", { name: "Este empreendimento já está cadastrado?" });
    expect(question).toHaveFocus();
    expect(within(question).getByRole("link")).toHaveAttribute("href", "/imoveis/empreendimentos/antigo");
    expect(push).not.toHaveBeenCalled();

    await userEvent.type(within(dialog).getByLabelText("Nome do empreendimento"), "2");
    expect(question).not.toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    await userEvent.click(await within(dialog).findByRole("button", { name: "Salvar mesmo assim" }));
    await waitFor(() => expect(push).toHaveBeenCalled());
    expect(sent.map((body) => body.accepts_same_name)).toEqual([undefined, undefined, true]);
  });
});
