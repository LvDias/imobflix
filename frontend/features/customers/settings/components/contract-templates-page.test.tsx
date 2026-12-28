import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { toast } from "sonner";
import { afterEach, beforeEach, expect, it } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { renderSignedIn } from "@/features/customers/shared/components/test-support";
import type { components } from "@/lib/api/schema";
import { currentUserKey } from "@/lib/session";
import { server } from "@/test/server";
import { ContractTemplatesPage } from "./contract-templates-page";

type Schemas = components["schemas"];
type Template = Schemas["ContractTemplateDto"];

const sale: Template = { id: "venda", version: 3, name: "Compra e venda", kind: "contract", text: "Comprador: {comprador}" };
let templates: Template[];
let sent: { method: string; body: unknown }[];

const refuse = (status: number, code: string, message = "Erro", field: string | null = null) =>
  HttpResponse.json({ error: { code, message, field } }, { status });

beforeEach(() => {
  templates = [sale];
  sent = [];
  server.use(
    http.get("*/api/contract-templates", () => HttpResponse.json({ data: templates.map(({ id, name, kind }) => ({ id, name, kind })) })),
    http.get("*/api/contract-templates/:id", ({ params }) => {
      const data = templates.find(({ id }) => id === params.id);
      return data ? HttpResponse.json({ data }) : refuse(404, "not_found");
    }),
    http.post("*/api/contract-templates", async ({ request }) => {
      const body = (await request.json()) as Schemas["RegisterContractTemplateBody"];
      sent.push({ method: "POST", body });
      const data = { id: body.action_id, version: 1, name: body.name, kind: body.kind, text: body.text };
      if (!templates.some(({ id }) => id === data.id)) templates = [...templates, data];
      return HttpResponse.json({ data }, { status: 201 });
    }),
    http.put("*/api/contract-templates/:id", async ({ request }) => {
      const { version, ...body } = (await request.json()) as Schemas["UpdateContractTemplateBody"];
      sent.push({ method: "PUT", body: { version, ...body } });
      if (version !== templates[0].version) return refuse(409, "conflict");
      templates = [{ ...templates[0], ...body, version: version + 1 }];
      return HttpResponse.json({ data: templates[0] });
    }),
    http.delete("*/api/contract-templates/:id", ({ params }) => {
      const data = templates.find(({ id }) => id === params.id);
      templates = templates.filter(({ id }) => id !== params.id);
      return data ? HttpResponse.json({ data }) : refuse(404, "not_found");
    }),
  );
});

afterEach(() => {
  toast.dismiss();
});

const open = () =>
  renderSignedIn(
    <>
      <ContractTemplatesPage />
      <Toaster />
    </>,
    ["customer:read", "customer:manage"],
  );
const press = async (name: string) => userEvent.click(await screen.findByRole("button", { name }));
const sheet = async (name: string) => within(await screen.findByRole("dialog", { name }));

it("starts empty, says that the text is of the broker, and saves what was written with the fields", async () => {
  templates = [];
  open();
  expect(await screen.findByText("Nenhum modelo ainda")).toBeInTheDocument();
  expect(screen.getByRole("note")).toHaveTextContent("O texto é seu. O Imobflix não oferece modelo pronto");
  await press("Novo modelo");
  const form = await sheet("Novo modelo");
  await userEvent.type(form.getByLabelText("Nome"), "Autorização de venda");
  await userEvent.click(form.getByRole("radio", { name: "Autorização" }));
  const text = form.getByLabelText<HTMLTextAreaElement>("Texto");
  await userEvent.type(text, "Eu,  autorizo.");
  text.setSelectionRange(4, 4);
  await userEvent.click(within(form.getByRole("group", { name: "Do vendedor" })).getByRole("button", { name: "Nome" }));
  expect(text).toHaveValue("Eu, {vendedor} autorizo.");
  expect(text).toHaveFocus();
  expect(text.selectionStart).toBe("Eu, {vendedor}".length);
  await userEvent.click(form.getByRole("button", { name: "Salvar" }));
  expect(await screen.findByText("Autorização de venda")).toBeInTheDocument();
  expect(sent).toEqual([
    {
      method: "POST",
      body: { action_id: expect.any(String), name: "Autorização de venda", kind: "authorization", text: "Eu, {vendedor} autorizo." },
    },
  ]);
});

it("warns about a field that does not exist, and saves anyway", async () => {
  open();
  await press("Editar Compra e venda");
  const form = await sheet("Editar modelo");
  await userEvent.type(await form.findByLabelText("Texto"), " {{xpto}");
  expect(form.getByText("Este campo não existe e fica no texto como você escreveu: {xpto}")).toBeInTheDocument();
  await userEvent.click(form.getByRole("button", { name: "Salvar" }));
  await waitFor(() => expect(sent).toEqual([
    { method: "PUT", body: { version: 3, name: sale.name, kind: "contract", text: "Comprador: {comprador} {xpto}" } },
  ]));
});

it("offers the address of the property and the amounts in words only while they are turned on", async () => {
  templates = [{ ...sale, text: "{valor_extenso}" }];
  const { client } = open();
  await press("Editar Compra e venda");
  const form = await sheet("Editar modelo");
  const text = await form.findByLabelText<HTMLTextAreaElement>("Texto");
  const group = within(form.getByRole("group", { name: "Do negócio" }));
  expect(group.getAllByRole("button")).toHaveLength(4);
  const warning = "Este campo não existe e fica no texto como você escreveu: {valor_extenso}";
  expect(form.getByText(warning)).toBeInTheDocument();
  act(() => void client.setQueryData<object>(currentUserKey, (user) => user && { ...user, contract_extra_fields_enabled: true }));
  await waitFor(() => expect(form.queryByText(warning)).not.toBeInTheDocument());
  await userEvent.click(group.getByRole("button", { name: "Endereço do imóvel" }));
  expect(text.value).toContain("{endereco_imovel}");
  expect(group.getByRole("button", { name: "Valor por extenso" })).toBeInTheDocument();
  expect(group.getByRole("button", { name: "Comissão por extenso" })).toBeInTheDocument();
});

it("duplicates only when it is saved", async () => {
  open();
  await press("Duplicar Compra e venda");
  const form = await sheet("Duplicar modelo");
  expect(await form.findByLabelText("Nome")).toHaveValue("Cópia de Compra e venda");
  expect(form.getByLabelText("Texto")).toHaveValue(sale.text);
  expect(sent).toEqual([]);
  await userEvent.click(form.getByRole("button", { name: "Salvar" }));
  expect(await screen.findByText("Cópia de Compra e venda")).toBeInTheDocument();
  expect(templates).toHaveLength(2);
});

it("saves nothing over what another person wrote, and reloads it when asked", async () => {
  open();
  await press("Editar Compra e venda");
  const form = await sheet("Editar modelo");
  await userEvent.type(await form.findByLabelText("Texto"), " meu");
  templates = [{ ...sale, version: 4, text: "Texto da Ana" }];
  await userEvent.click(form.getByRole("button", { name: "Salvar" }));
  expect(await form.findByText(/Copie o seu texto antes de recarregar/)).toBeInTheDocument();
  expect(form.getByLabelText("Texto")).toHaveValue(`${sale.text} meu`);
  await userEvent.click(form.getByRole("button", { name: "Recarregar" }));
  await waitFor(() => expect(form.getByLabelText("Texto")).toHaveValue("Texto da Ana"));
  await userEvent.type(form.getByLabelText("Texto"), " e meu");
  await userEvent.click(form.getByRole("button", { name: "Salvar" }));
  await waitFor(() => expect(templates[0]).toMatchObject({ version: 5, text: "Texto da Ana e meu" }));
});

it("repeats a lost creation with the same code, and keeps the text of a template that somebody removed", async () => {
  const codes: string[] = [];
  server.use(
    http.post("*/api/contract-templates", async ({ request }) => {
      codes.push(((await request.clone().json()) as Schemas["RegisterContractTemplateBody"]).action_id);
      return codes.length === 1 ? HttpResponse.error() : undefined;
    }),
  );
  open();
  await press("Duplicar Compra e venda");
  const copy = await sheet("Duplicar modelo");
  await userEvent.click(await copy.findByRole("button", { name: "Salvar" }));
  expect(await copy.findByText(/ele não será salvo duas vezes/)).toBeInTheDocument();
  await userEvent.click(copy.getByRole("button", { name: "Salvar" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  expect(codes).toHaveLength(2);
  expect(codes[0]).toBe(codes[1]);

  await press("Editar Compra e venda");
  const form = await sheet("Editar modelo");
  await userEvent.type(await form.findByLabelText("Texto"), " meu");
  server.use(http.put("*/api/contract-templates/:id", () => refuse(404, "not_found")));
  await userEvent.click(form.getByRole("button", { name: "Salvar" }));
  await waitFor(() => expect(document.querySelector("[data-slot=save-failure]")).toBeInTheDocument());
  expect(form.getByLabelText("Texto")).toHaveValue(`${sale.text} meu`);
});

it("asks before removing", async () => {
  open();
  await press("Remover Compra e venda");
  const question = within(await screen.findByRole("alertdialog", { name: "Remover o modelo Compra e venda?" }));
  expect(templates).toHaveLength(1);
  await userEvent.click(question.getByRole("button", { name: "Remover modelo" }));
  expect(await screen.findByText("Nenhum modelo ainda")).toBeInTheDocument();
  expect(templates).toEqual([]);
});
