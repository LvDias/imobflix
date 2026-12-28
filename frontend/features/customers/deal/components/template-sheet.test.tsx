import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { Activity } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { freezePage } from "@/components/shared/freeze-page";
import { bia as biaContact } from "@/features/customers/contacts/components/test-support";
import { renderSignedIn } from "@/features/customers/shared/components/test-support";
import type { components } from "@/lib/api/schema";
import { currentUserKey } from "@/lib/session";
import { server } from "@/test/server";
import { TemplatesSection } from "./templates-section";
import { bia, caio, openDeal, refuse } from "./test-support";

type Schemas = components["schemas"];

const push = vi.hoisted(() => vi.fn());
vi.mock("next/navigation", () => ({ useRouter: () => ({ push }) }));

const owner = ["customer:read", "customer:document", "customer:manage"];
const template: Schemas["ContractTemplateDto"] = {
  id: "modelo",
  version: 1,
  name: "Compra e venda",
  kind: "contract",
  text: "Comprador: {comprador}, CPF {cpf_comprador}, RG {rg_comprador}.\nVendedor: {vendedor}, {profissao_vendedor}.",
};
let templates: Schemas["ContractTemplateDto"][];
let read: string[];
let reveals: { id: string; field: string }[];

beforeEach(() => {
  push.mockReset();
  templates = [template];
  read = [];
  reveals = [];
  server.use(
    http.get("*/api/contract-templates", () => HttpResponse.json({ data: templates.map(({ id, name, kind }) => ({ id, name, kind })) })),
    http.get("*/api/contract-templates/:id", ({ params }) => HttpResponse.json({ data: templates.find(({ id }) => id === params.id) })),
    http.get("*/api/contacts/:id", ({ params }) => {
      read.push(String(params.id));
      const { name } = params.id === bia.contact_id ? bia : caio;
      return HttpResponse.json({ data: { ...biaContact, id: params.id, name } });
    }),
    http.post("*/api/contacts/:id/reveals", async ({ params, request }) => {
      const { field } = (await request.json()) as Schemas["RevealContactFieldBody"];
      reveals.push({ id: String(params.id), field });
      return HttpResponse.json({ data: { value: field === "document" ? "52998224725" : "1234567" } });
    }),
  );
});

async function open(deal = openDeal, permissions = owner, contract_extra_fields_enabled?: boolean) {
  const { client } = renderSignedIn(<TemplatesSection id="contratos" title="Contratos e autorizações" deal={deal} />, permissions);
  if (contract_extra_fields_enabled) {
    act(() => void client.setQueryData<object>(currentUserKey, (user) => user && { ...user, contract_extra_fields_enabled }));
  }
  await userEvent.click(screen.getByRole("button", { name: "Preencher um modelo" }));
  return within(await screen.findByRole("dialog", { name: "Preencher um modelo" }));
}

async function choose(deal = openDeal, permissions = owner, hasExtraFields = false) {
  const sheet = await open(deal, permissions, hasExtraFields);
  await userEvent.selectOptions(await sheet.findByLabelText("Modelo"), "Compra e venda (Contrato)");
  return sheet;
}

const onPaper = () => document.querySelector("body > [data-print]");

it("fills, asks for each protected number by itself, and copies and prints what is on the screen", async () => {
  const user = userEvent.setup();
  const print = vi.fn();
  vi.stubGlobal("print", print);
  const sheet = await choose();
  expect(await sheet.findByText("________ [não mostrado: CPF de Bia Inventada]")).toBeInTheDocument();
  expect(sheet.getByText("2 campos em branco, marcados no texto.")).toBeInTheDocument();
  expect(sheet.getByText(/O Imobflix não confere se este texto serve para o caso\./)).toBeInTheDocument();
  expect(reveals).toEqual([]);

  await user.click(sheet.getByRole("button", { name: "Mostrar CPF de Bia Inventada" }));
  const number = await sheet.findByText("529.982.247-25");
  expect(number).toHaveAttribute("data-revealed");
  expect(reveals).toEqual([{ id: bia.contact_id, field: "document" }]);
  expect(sheet.getByText("________ [não mostrado: RG de Bia Inventada]")).toBeInTheDocument();
  expect(sheet.getByText("1 campo em branco, marcado no texto.")).toBeInTheDocument();

  const text =
    "Comprador: Bia Inventada, CPF 529.982.247-25, RG ________ [não mostrado: RG de Bia Inventada].\nVendedor: Caio Teste, Arquiteta.";
  await user.click(sheet.getByRole("button", { name: "Copiar texto" }));
  expect(await navigator.clipboard.readText()).toBe(text);
  await user.click(sheet.getByRole("button", { name: "Imprimir" }));
  expect(print).toHaveBeenCalledOnce();
  expect(onPaper()).toHaveTextContent(text, { normalizeWhitespace: false });
  vi.unstubAllGlobals();
});

it("forgets the number when it is hidden and when the sheet closes", async () => {
  const sheet = await choose();
  await userEvent.click(await sheet.findByRole("button", { name: "Mostrar RG de Bia Inventada" }));
  expect(await sheet.findByText("1234567")).toBeInTheDocument();
  await userEvent.click(sheet.getByRole("button", { name: "Ocultar RG de Bia Inventada" }));
  expect(sheet.queryByText("1234567")).not.toBeInTheDocument();
  await userEvent.click(sheet.getByRole("button", { name: "Mostrar RG de Bia Inventada" }));
  expect(await sheet.findByText("1234567")).toBeInTheDocument();
  await userEvent.keyboard("{Escape}");
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  expect(document.body).not.toHaveTextContent("1234567");
  expect(onPaper()).toBeNull();
});

it("says why a number was not shown, and keeps it blank", async () => {
  server.use(http.post("*/api/contacts/:id/reveals", () => refuse(429, "rate_limited")));
  const sheet = await choose();
  await userEvent.click(await sheet.findByRole("button", { name: "Mostrar CPF de Bia Inventada" }));
  expect(await sheet.findByText("Você consultou muitos documentos. Aguarde um pouco e tente de novo.")).toBeInTheDocument();
  expect(sheet.getByText("________ [não mostrado: CPF de Bia Inventada]")).toBeInTheDocument();
});

it("offers nothing of a customer that this person may not see in full", async () => {
  const parties = openDeal.parties.map((party) => (party.role === "buyer" ? { ...party, access: "deal" as const } : party));
  const sheet = await choose({ ...openDeal, parties });
  expect(await sheet.findByText("________ [sem acesso: CPF de Bia Inventada]")).toBeInTheDocument();
  expect(sheet.queryByRole("button", { name: /^Mostrar/ })).not.toBeInTheDocument();
  expect(read).toEqual([caio.contact_id]);
});

it("shows what was typed as text", async () => {
  const parties = [{ ...openDeal.parties[0], name: "<img src=x onerror=alert(1)>" }, { ...openDeal.parties[1], name: "{valor}" }];
  templates = [{ ...template, text: "<b>{comprador}</b> {vendedor}" }];
  const sheet = await choose({ ...openDeal, parties });
  expect(await sheet.findByText("<img src=x onerror=alert(1)>")).toBeInTheDocument();
  expect(sheet.getByText("{valor}")).toBeInTheDocument();
  expect(document.querySelector("img, b")).toBeNull();
});

it("does not take a failure for missing data: copying and printing wait", async () => {
  let isDown = true;
  server.use(http.get("*/api/contacts/:id", () => (isDown ? refuse(500, "internal") : undefined)));
  const sheet = await choose();
  expect(await sheet.findByText("Não foi possível carregar os dados dos clientes.")).toBeInTheDocument();
  expect(sheet.queryByRole("button", { name: "Copiar texto" })).not.toBeInTheDocument();
  expect(onPaper()).toBeNull();
  isDown = false;
  await userEvent.click(sheet.getByRole("button", { name: "Tentar novamente" }));
  expect(await sheet.findByRole("button", { name: "Copiar texto" })).toBeInTheDocument();
});

describe("the address of the property", () => {
  const deal = { ...openDeal, linked_property: { id: "imovel", code: "IM-0042", is_removed: false } };
  const missing = "________ [falta: Endereço do imóvel]";
  const property = {
    zip_code: "74000000",
    street: "Rua Inventada",
    number: "10",
    district: "Centro",
    city: "Goiânia",
    state: "GO",
    private_notes: "Nota reservada",
  };
  let asked: number;

  function serveProperty(respond: () => Response) {
    asked = 0;
    server.use(
      http.get("*/api/properties/imovel", () => {
        asked += 1;
        return respond();
      }),
    );
  }

  beforeEach(() => {
    templates = [{ ...template, text: "{endereco_imovel} ({valor_extenso})" }];
    serveProperty(() => HttpResponse.json({ data: property }));
  });

  it("comes from the property of the deal, with the amount in words", async () => {
    const sheet = await choose(deal, owner, true);
    expect(await sheet.findByText("Rua Inventada, 10, Centro, Goiânia/GO, CEP 74000-000")).toBeInTheDocument();
    expect(sheet.getByText("trezentos e cinquenta mil reais")).toBeInTheDocument();
    expect(sheet.getByText("Nenhum campo em branco.")).toBeInTheDocument();
    expect(asked).toBe(1);
  });

  it("is missing for who the API does not show it to", async () => {
    serveProperty(() => refuse(404, "not_found"));
    const sheet = await choose(deal, owner, true);
    expect(await sheet.findByText(missing)).toBeInTheDocument();
    expect(sheet.getByRole("button", { name: "Copiar texto" })).toBeInTheDocument();
  });

  it("is missing in a deal without a property, and nothing is asked", async () => {
    const sheet = await choose(openDeal, owner, true);
    expect(await sheet.findByText(missing)).toBeInTheDocument();
    expect(asked).toBe(0);
  });

  it("does not take a failure for a missing address", async () => {
    let isDown = true;
    serveProperty(() => (isDown ? refuse(500, "internal") : HttpResponse.json({ data: property })));
    const sheet = await choose(deal, owner, true);
    expect(await sheet.findByText("Não foi possível carregar o endereço do imóvel.")).toBeInTheDocument();
    expect(sheet.queryByRole("button", { name: "Copiar texto" })).not.toBeInTheDocument();
    isDown = false;
    await userEvent.click(sheet.getByRole("button", { name: "Tentar novamente" }));
    expect(await sheet.findByText("Rua Inventada, 10, Centro, Goiânia/GO, CEP 74000-000")).toBeInTheDocument();
  });

  it("stays as it was typed while the switch is off, and nothing is asked", async () => {
    const sheet = await choose(deal);
    const notice = "Estes campos não existem e saem como no modelo: {endereco_imovel}, {valor_extenso}";
    expect(await sheet.findByText(notice)).toBeInTheDocument();
    expect(onPaper()).toHaveTextContent("{endereco_imovel} ({valor_extenso})");
    expect(asked).toBe(0);
  });
});

it("says that there is no template, and gives the way only to who may create one", async () => {
  templates = [];
  const sheet = await open();
  await userEvent.click(await sheet.findByRole("link", { name: "Criar um modelo" }));
  await waitFor(() => expect(push).toHaveBeenCalledExactlyOnceWith("/configuracoes/modelos"));
});

it("sends who only uses the templates to who creates them", async () => {
  templates = [];
  const sheet = await open(openDeal, ["customer:read"]);
  expect(await sheet.findByText("Nenhum modelo ainda. O titular ou um administrador cria em Configurações.")).toBeInTheDocument();
  expect(sheet.queryByRole("link")).not.toBeInTheDocument();
});

it("names a field that does not exist, and does not say that nothing is blank", async () => {
  templates = [{ ...template, text: "{comprador}, CPF {cpf_compradro}, {}" }];
  const sheet = await choose();
  expect(await sheet.findByText("Estes campos não existem e saem como no modelo: {cpf_compradro}, {}")).toBeInTheDocument();
  expect(sheet.queryByText("Nenhum campo em branco.")).not.toBeInTheDocument();
});

it("says that nothing is blank when every field was filled", async () => {
  templates = [{ ...template, text: "{comprador}" }];
  const sheet = await choose();
  expect(await sheet.findByText("Nenhum campo em branco.")).toBeInTheDocument();
  expect(sheet.queryByText(/não existe/)).not.toBeInTheDocument();
});

it("leaves nothing of the text for paper in the page that stays after a change of account", async () => {
  templates = [{ ...template, text: "Cláusula para {comprador}" }];
  const sheet = await choose();
  await sheet.findByRole("button", { name: "Imprimir" });
  expect(onPaper()).toHaveTextContent("Cláusula para Bia Inventada");
  const copy = freezePage().copies.find((node) => node.matches("[data-print]"));
  expect(copy).toBeEmptyDOMElement();
});

it("hides the numbers again when another template is chosen", async () => {
  templates = [template, { ...template, id: "outro", name: "Locação" }];
  const sheet = await choose();
  await userEvent.click(await sheet.findByRole("button", { name: "Mostrar RG de Bia Inventada" }));
  expect(await sheet.findByText("1234567")).toBeInTheDocument();
  await userEvent.selectOptions(sheet.getByLabelText("Modelo"), "Locação (Contrato)");
  expect(await sheet.findByText("________ [não mostrado: RG de Bia Inventada]")).toBeInTheDocument();
  expect(document.body).not.toHaveTextContent("1234567");
});

it("reads the list again when the chosen template was removed meanwhile", async () => {
  templates = [template, { ...template, id: "outro", name: "Locação" }];
  server.use(http.get("*/api/contract-templates/modelo", () => refuse(404, "not_found")));
  const sheet = await open();
  await sheet.findByRole("option", { name: "Compra e venda (Contrato)" });
  templates = templates.slice(1);
  await userEvent.selectOptions(sheet.getByLabelText("Modelo"), "Compra e venda (Contrato)");
  await waitFor(() => expect(sheet.queryByRole("option", { name: "Compra e venda (Contrato)" })).not.toBeInTheDocument());
  expect(sheet.getByLabelText("Modelo")).toHaveValue("");
  expect(sheet.getByRole("option", { name: "Locação (Contrato)" })).toBeInTheDocument();
  expect(sheet.queryByText("Não foi possível carregar o modelo.")).not.toBeInTheDocument();
});

it("drops the text for paper and the number when the page is left with the sheet open", async () => {
  const place = (mode: "visible" | "hidden") => (
    <Activity mode={mode}>
      <TemplatesSection id="contratos" title="Contratos e autorizações" deal={openDeal} />
    </Activity>
  );
  const { rerender } = renderSignedIn(place("visible"), owner);
  await userEvent.click(screen.getByRole("button", { name: "Preencher um modelo" }));
  const sheet = within(await screen.findByRole("dialog", { name: "Preencher um modelo" }));
  await userEvent.selectOptions(await sheet.findByLabelText("Modelo"), "Compra e venda (Contrato)");
  await userEvent.click(await sheet.findByRole("button", { name: "Mostrar RG de Bia Inventada" }));
  await waitFor(() => expect(onPaper()).toHaveTextContent("1234567"));
  rerender(place("hidden"));
  expect(onPaper()).toBeNull();
  await waitFor(() => expect(document.body).not.toHaveTextContent("1234567"));
});
