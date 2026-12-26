import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { beforeEach, expect, it, onTestFinished, vi } from "vitest";
import type { Arrival } from "@/features/customers/shared/api/use-arrival";
import type { PrivacyActionsType } from "@/features/customers/shared/components/privacy-slots";
import { member, renderSignedIn, serveMembers } from "@/features/customers/shared/components/test-support";
import { server } from "@/test/server";
import type { Contact } from "../api/use-contacts";
import { ContactPage } from "./contact-page";
import { bia, refuse, serveRecord } from "./test-support";
import { openRowsWhenShown } from "@/features/customers/shared/components/open-rows";

const { goBack } = vi.hoisted(() => ({ goBack: vi.fn() }));
vi.mock("next/navigation", () => ({ useRouter: () => ({ replace: vi.fn(), back: goBack }) }));

const title = "Este cliente chegou de uma imobiliária";
const nothing: Arrival = {
  arrived_at: "2026-12-24T01:00:00Z",
  told_at: null,
  reviewed_at: null,
  changes: [],
  same_document_as: null,
  may_be_repeated: false,
  missing_files: [],
  missing_files_count: 0,
  documents_waited_until: null,
  files_may_name_others: false,
};
const text =
  "Olá, Bia! Aqui é Caio Teste. Saí da imobiliária e continuo cuidando do seu atendimento. Os seus dados de cadastro agora estão comigo. Se quiser corrigir ou apagar algum dado, é só responder esta mensagem.";
const everything = ["customer:read", "customer:write", "customer:document", "customer:manage"];

let arrival: Arrival | null;
let contact: Contact;
let asked: number;
let sent: string[];

beforeEach(() => {
  arrival = nothing;
  contact = bia;
  asked = 0;
  sent = [];
  serveMembers([{ ...member("caio", "Caio Teste"), role: "owner" }, member("ana", "Ana Exemplo", true)]);
  serveRecord(() => contact);
  server.use(
    http.get("*/api/contacts/:id/arrival", () => {
      asked += 1;
      return HttpResponse.json({ data: arrival });
    }),
    http.post("*/api/contacts/:id/arrival/:step", ({ params }) => {
      sent.push(String(params.step));
      if (arrival) arrival = { ...arrival, [`${String(params.step)}_at`]: "2026-12-25T15:00:00Z" };
      return new HttpResponse(null, { status: 204 });
    }),
  );
});

const Merge: PrivacyActionsType = ({ mergeWith }) => <p>{mergeWith && `Unindo com ${mergeWith.name}`}</p>;
const open = (permissions = everything, kind: "agency" | "individual" = "individual") =>
  (openRowsWhenShown(), renderSignedIn(<ContactPage id={bia.id} PrivacyActions={Merge} />, permissions, kind));
const card = async () => within(await screen.findByRole("region", { name: title }));

it("gives the text to tell the customer, signed by the owner of the account, and sends nothing by itself", async () => {
  open();
  const shown = await card();
  expect(shown.getByText("Em 23/12/2026.")).toBeInTheDocument();
  const link = await shown.findByRole("link", { name: /^Escrever no WhatsApp/ });
  const address = new URL(link.getAttribute("href")!);
  expect(address.origin + address.pathname).toBe("https://wa.me/5562999990000");
  expect(address.searchParams.get("text")).toBe(text);
  expect(link).toHaveAttribute("rel", "noopener noreferrer");
  expect(shown.getByText(text)).toBeInTheDocument();
  expect(shown.getByRole("button", { name: "Copiar texto" })).toBeInTheDocument();
  expect(shown.getAllByRole("listitem")).toHaveLength(2);
  expect(sent).toEqual([]);
});

it("shows only what applies, each with its words", async () => {
  arrival = {
    ...nothing,
    changes: [{ block: "address", changed_on: "2026-12-10" }],
    same_document_as: { id: "outra", name: "Bia de Antes" },
    may_be_repeated: true,
    missing_files: ["rg.pdf", "contrato.pdf"],
    missing_files_count: 2,
    documents_waited_until: "2026-12-20",
    files_may_name_others: true,
  };
  open();
  const shown = await card();
  expect(shown.getAllByRole("listitem").slice(1).map((item) => item.textContent)).toEqual([
    "A imobiliária alterou o endereço em 10/12/2026. Aqui está o valor que você tinha registrado. Confira com o cliente.",
    "Este CPF já está no cadastro de Bia de Antes, na sua conta. Por isso ele não foi repetido aqui.Unir com Bia de Antes",
    "Pode ser repetido.",
    "Arquivo não encontrado: rg.pdf.Arquivo não encontrado: contrato.pdf.Peça de novo ao cliente.",
    "Os documentos foram apagados porque a conta não foi criada até 20/12/2026.",
    "A base legal chegou como “Procedimentos para contrato”. Confira se é essa.Conferir a base legal",
    "Os documentos podem citar outra pessoa do negócio, que não veio. Confira antes de usar.",
  ]);
  expect(shown.getByRole("link", { name: "Bia de Antes" })).toHaveAttribute("href", "/clientes/outra");
  await userEvent.click(shown.getByRole("button", { name: "Unir com Bia de Antes" }));
  expect(screen.getByText("Unindo com Bia de Antes")).toBeInTheDocument();
});

it.each([
  [1, "Um arquivo não foi encontrado."],
  [3, "3 arquivos não foram encontrados."],
])("says only how many files are missing (%i) to who does not see documents", async (missing_files_count, words) => {
  arrival = { ...nothing, missing_files_count };
  open(["customer:read"]);
  const shown = await card();
  expect(shown.getByText(words)).toBeInTheDocument();
  expect(shown.queryByText(/Arquivo não encontrado/)).not.toBeInTheDocument();
  // Reading is not enough to mark.
  expect(shown.queryByRole("button", { name: /^Já/ })).not.toBeInTheDocument();
});

it("marks each step once, keeps the day and leaves the focus on what changed", async () => {
  arrival = { ...nothing, may_be_repeated: true };
  open();
  const shown = await card();
  await userEvent.click(shown.getByRole("button", { name: "Já avisei" }));
  await waitFor(() => expect(shown.getByText("Avisado em 25/12/2026.")).toHaveFocus());
  expect(shown.queryByRole("link", { name: /WhatsApp/ })).not.toBeInTheDocument();
  expect(shown.getByText("Pode ser repetido.")).toBeInTheDocument();
  await userEvent.click(shown.getByRole("button", { name: "Já conferi" }));
  await waitFor(() => expect(shown.getByRole("heading", { name: title })).toHaveFocus());
  expect(shown.queryByText("Pode ser repetido.")).not.toBeInTheDocument();
  expect(shown.queryByRole("button")).not.toBeInTheDocument();
  expect(shown.getByText("Avisado em 25/12/2026.")).toBeInTheDocument();
  expect(sent).toEqual(["told", "reviewed"]);
});

it("moves the focus with each step also when the click leaves it on the page, as in Safari", async () => {
  renderSignedIn(
    <main tabIndex={-1}>
      <ContactPage id={bia.id} PrivacyActions={Merge} />
    </main>,
    everything,
  );
  const shown = await card();
  const clickInSafari = (name: string) => {
    screen.getByRole("main").focus();
    fireEvent.click(shown.getByRole("button", { name }));
  };
  clickInSafari("Já avisei");
  await waitFor(() => expect(shown.getByText("Avisado em 25/12/2026.")).toHaveFocus());
  clickInSafari("Já conferi");
  await waitFor(() => expect(shown.getByRole("heading", { name: title })).toHaveFocus());
});

it.each([
  ["somewhere that stays", "Editar Contato", "Editar Contato"],
  ["a button that goes away with the step", "Copiar texto", null],
])("handles who went to %s while the mark was being saved", async (_, name, kept) => {
  const { promise: held, resolve: release } = Promise.withResolvers<void>();
  server.use(
    http.post("*/api/contacts/:id/arrival/told", async () => {
      await held;
      arrival = { ...nothing, told_at: "2026-12-25T15:00:00Z" };
      return new HttpResponse(null, { status: 204 });
    }),
  );
  open();
  const shown = await card();
  await userEvent.click(shown.getByRole("button", { name: "Já avisei" }));
  const elsewhere = screen.getByRole("button", { name });
  elsewhere.focus();
  release();
  const told = await shown.findByText("Avisado em 25/12/2026.");
  await waitFor(() => expect(shown.getByRole("button", { name: "Já conferi" })).toHaveAttribute("aria-disabled", "false"));
  await waitFor(() => expect(kept ? elsewhere : told).toHaveFocus());
});

it("goes to the legal basis of this record, not of one kept hidden, and leaves the address alone", async () => {
  const hidden = document.createElement("h2");
  hidden.id = "perfil";
  hidden.tabIndex = -1;
  hidden.checkVisibility = () => false;
  document.body.prepend(hidden);
  onTestFinished(() => hidden.remove());
  open();
  const address = window.location.href;
  await userEvent.click((await card()).getByRole("button", { name: "Conferir a base legal" }));
  expect(screen.getByRole("heading", { name: "Perfil e origem" })).toHaveFocus();
  expect(window.location.href).toBe(address);
});

it("goes back to the list with its filters when the person came from it", async () => {
  const entries = () => [{ url: "http://localhost/clientes?chegada=pendentes&perfil=comprador" }, { url: window.location.href }];
  vi.stubGlobal("navigation", { currentEntry: { index: 1 }, entries });
  onTestFinished(() => void vi.unstubAllGlobals());
  open();
  await userEvent.click(screen.getByRole("link", { name: "Clientes" }));
  expect(goBack).toHaveBeenCalledOnce();
});

it("keeps the step to do when marking fails", async () => {
  server.use(http.post("*/api/contacts/:id/arrival/told", () => refuse(500)));
  open();
  const shown = await card();
  await userEvent.click(shown.getByRole("button", { name: "Já avisei" }));
  expect(await shown.findByRole("alert")).toBeInTheDocument();
  expect(shown.getByRole("button", { name: "Já avisei" })).toBeInTheDocument();
});

it("calls a company by its whole name", async () => {
  contact = { ...bia, contact_type: "company", name: "Construtora Inventada" };
  open();
  expect(await (await card()).findByText(/^Olá, Construtora Inventada!/)).toBeInTheDocument();
});

it("changes nothing for who did not arrive, when it fails, and in an agency", async () => {
  arrival = null;
  const none = open();
  await waitFor(() => expect(asked).toBe(1));
  await screen.findByRole("region", { name: "Contato" });
  expect(screen.queryByText(title)).not.toBeInTheDocument();
  const before = none.container.textContent;
  none.unmount();

  let failed = 0;
  server.use(
    http.get("*/api/contacts/:id/arrival", () => {
      failed += 1;
      return refuse(500);
    }),
  );
  const broken = open();
  await waitFor(() => expect(failed).toBe(1));
  await waitFor(() => expect(broken.container.textContent).toBe(before));
  broken.unmount();

  open(everything, "agency");
  await screen.findByRole("region", { name: "Contato" });
  expect(failed).toBe(1);
});
