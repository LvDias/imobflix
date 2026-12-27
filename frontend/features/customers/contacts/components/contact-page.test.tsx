import { onlineManager } from "@tanstack/react-query";
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { delay, http, HttpResponse } from "msw";
import { File as NodeFile } from "node:buffer";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, onTestFinished, vi } from "vitest";
import { businessDate } from "@/components/shared/business-date";
import { Toaster } from "@/components/ui/sonner";
import type { PrivacyActionsType } from "@/features/customers/shared/components/privacy-slots";
import { member, renderSignedIn, serveMembers } from "@/features/customers/shared/components/test-support";
import { CustomersWatch } from "@/features/customers/shared/components/customers-watch";
import type { components } from "@/lib/api/schema";
import { currentUserKey } from "@/lib/session";
import { expectFailureAfterDiscarding, heldRequest } from "@/test/late-failure";
import { hidePage, PageLeftBehind } from "@/test/page-left-behind";
import { loseNetworkIn } from "@/test/network-gone";
import { server } from "@/test/server";
import "@/test/nothing-seen";
import { ContactPage } from "./contact-page";
import { bia, launch, list, refuse, serveRecord, summary, vip } from "./test-support";
import { openRowsWhenShown } from "@/features/customers/shared/components/open-rows";

const { replace } = vi.hoisted(() => ({ replace: vi.fn() }));
vi.mock("next/navigation", () => ({ useRouter: () => ({ replace }) }));

const assistant = ["customer:read", "customer:write"];
const broker = [...assistant, "customer:document"];
let contact: components["schemas"]["ContactDto"];
let changes: unknown[];

const PrivacyActions: PrivacyActionsType = ({ mergeWith }) => <p>Privacidade {mergeWith?.name}</p>;

const open = (permissions = broker) =>
  (openRowsWhenShown(), renderSignedIn(
    <>
      <PageLeftBehind>
        <ContactPage id={bia.id} PrivacyActions={PrivacyActions} />
      </PageLeftBehind>
      <Toaster />
    </>,
    permissions,
  ));
const section = (name: string) => screen.findByRole("region", { name });
const press = async (name: string | RegExp) => userEvent.click(await screen.findByRole("button", { name }));
const edit = async (title: string) => {
  await section(title);
  await press(`Editar ${title}`);
  return screen.findByRole("dialog", { name: `Editar ${title}` });
};

afterEach(() => {
  toast.dismiss();
});

beforeEach(() => {
  vi.useFakeTimers({ now: new Date("2026-12-22T15:00:00Z"), toFake: ["Date"] });
  vi.stubGlobal("requestAnimationFrame", (callback: () => void) => setTimeout(callback));
  replace.mockReset();
  serveMembers([member("membro-ana", "Ana Exemplo", true)]);
  contact = bia;
  changes = [];
  serveRecord(() => contact);
  server.use(
    http.patch("*/api/contacts/:id", async ({ request }) => {
      changes.push(await request.json());
      contact = { ...contact, version: contact.version + 1 };
      return HttpResponse.json({ data: contact });
    }),
  );
  return () => vi.useRealTimers();
});

describe("data", () => {
  it("shows every section, with the age and the names in Portuguese", async () => {
    open();
    expect(await screen.findByRole("heading", { level: 1, name: "Bia Inventada" })).toBeInTheDocument();
    expect(within(await section("Sobre a pessoa")).getByText("12/03/1985 · 41 anos")).toBeInTheDocument();
    expect(screen.getByText("Casado(a)")).toBeInTheDocument();
    expect(screen.getByText("74000-000")).toBeInTheDocument();
    expect(screen.getByText("Procedimentos para contrato")).toBeInTheDocument();
    expect(screen.getByText("Anúncio")).toBeInTheDocument();
    const [newDeal] = screen.getAllByRole("link", { name: "Novo negócio" });
    expect(newDeal).toHaveAttribute("href", `/negocios?novo=1&cliente=${bia.id}`);
  });

  it.each([
    ["+5562999990000", "https://wa.me/5562999990000"],
    ["+351912345678", "https://wa.me/351912345678"],
  ])("writes to %s and calls it, saying to whom, above the blocks", async (whatsapp, address) => {
    contact = { ...bia, whatsapp };
    open();
    const data = screen;
    const write = await data.findByRole("link", { name: `Escrever no WhatsApp: ${bia.name} (abre em nova aba)` });
    expect(write).toHaveAttribute("href", address);
    expect(write).toHaveAttribute("rel", "noopener noreferrer");
    expect(data.getByRole("link", { name: `Ligar: ${bia.name}` })).toHaveAttribute("href", `tel:${whatsapp}`);
  });

  it("asks a company for a CNPJ, and not for RG or birth date", async () => {
    contact = { ...bia, contact_type: "company", document: null, rg: null };
    open();
    expect(within(await section("Documentos pessoais")).getByText("CNPJ")).toBeInTheDocument();
    expect(screen.queryByText("RG")).not.toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "Sobre a pessoa" })).not.toBeInTheDocument();
  });

  it("saves only the fields of the section, with the version, and returns the focus", async () => {
    open();
    const dialog = await edit("Sobre a pessoa");
    await userEvent.clear(within(dialog).getByLabelText("Profissão (opcional)"));
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("Dados salvos.")).toBeInTheDocument();
    expect(changes).toEqual([{ version: 3, birth_date: "1985-03-12", marital_status: "married", profession: null }]);
    await waitFor(() => expect(screen.getByRole("button", { name: "Editar Sobre a pessoa" })).toHaveFocus());
  });

  it("says that it failed after being discarded", async () => {
    const { release, fail } = heldRequest();
    server.use(http.patch("*/api/contacts/:id", fail));
    open();
    const dialog = await edit("Contato");
    await userEvent.type(within(dialog).getByLabelText("Nome"), " de Tal");
    await expectFailureAfterDiscarding(dialog, { title: "Editar Contato", release });
  });

  it("shows what was saved after all once the sheet whose answer was lost goes away", async () => {
    server.use(
      http.patch("*/api/contacts/:id", () => {
        contact = { ...contact, name: "Bia Salva", version: 4 };
        return HttpResponse.error();
      }),
    );
    open();
    const dialog = await edit("Contato");
    await userEvent.type(within(dialog).getByLabelText("Nome"), " de Tal");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    expect(await within(dialog).findByText(/^Não deu para confirmar se foi salvo\. Verifique sua conexão/)).toBeInTheDocument();
    expect(within(dialog).getByLabelText("Nome")).toHaveValue("Bia Inventada de Tal");
    expect(screen.queryByText("Bia Salva")).not.toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    await press("Descartar");
    expect(await screen.findByRole("heading", { level: 1, name: "Bia Salva" })).toBeInTheDocument();
  });

  it("shows it by itself when the network comes back after the sheet went away", async () => {
    onTestFinished(() => onlineManager.setOnline(true));
    server.use(
      http.patch("*/api/contacts/:id", () => {
        contact = { ...contact, name: "Bia Salva", version: 4 };
        onlineManager.setOnline(false);
        return HttpResponse.error();
      }),
    );
    open();
    const dialog = await edit("Contato");
    await userEvent.type(within(dialog).getByLabelText("Nome"), " de Tal");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    await within(dialog).findByText(/^Não deu para confirmar se foi salvo/);
    await userEvent.keyboard("{Escape}");
    await press("Descartar");
    await waitFor(() => expect(dialog).not.toBeInTheDocument());
    expect(screen.queryByRole("heading", { level: 1, name: "Bia Salva" })).not.toBeInTheDocument();
    act(() => onlineManager.setOnline(true));
    expect(await screen.findByRole("heading", { level: 1, name: "Bia Salva" })).toBeInTheDocument();
  });

  it.each([
    ["at once", false],
    ["on the second try, that the API refuses", true],
  ])("takes a change whose answer was lost as saved when the record is as asked: %s", async (_, isUnread) => {
    let isDown = isUnread;
    server.use(
      http.patch("*/api/contacts/:id", async ({ request }) => {
        const { version, ...sent } = (await request.json()) as { version: number; name: string };
        if (version !== contact.version) return refuse(409, "Mudou", null, "conflict");
        contact = { ...contact, ...sent, version: 4 };
        return HttpResponse.error();
      }),
      http.get("*/api/contacts/:id", () => (isDown ? HttpResponse.error() : HttpResponse.json({ data: contact }))),
    );
    isDown = false;
    open();
    const dialog = await edit("Contato");
    isDown = isUnread;
    await userEvent.type(within(dialog).getByLabelText("Nome"), " de Tal");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    if (isUnread) {
      expect(await within(dialog).findByText(/^Não deu para confirmar se foi salvo/)).toBeInTheDocument();
      isDown = false;
      await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    }
    expect(await screen.findByText("Dados salvos.")).toBeInTheDocument();
    expect(await screen.findByRole("heading", { level: 1, name: "Bia Inventada de Tal" })).toBeInTheDocument();
    expect(screen.queryByText(/alterados em outro lugar/)).not.toBeInTheDocument();
  });

  it("says the doubt when the record does not answer in ten seconds either, and keeps what was typed", async () => {
    const start = AbortSignal.timeout.bind(AbortSignal);
    const limits: number[] = [];
    const timeout = vi.spyOn(AbortSignal, "timeout").mockImplementation((limit) => {
      limits.push(limit);
      return start(50);
    });
    onTestFinished(() => timeout.mockRestore());
    open();
    const dialog = await edit("Contato");
    server.use(
      http.patch("*/api/contacts/:id", () => HttpResponse.error()),
      http.get("*/api/contacts/:id", async () => {
        await delay("infinite");
        return HttpResponse.json({ data: contact });
      }),
    );
    await userEvent.type(within(dialog).getByLabelText("Nome"), " de Tal");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    expect(await within(dialog).findByText(/^Não deu para confirmar se foi salvo/)).toBeInTheDocument();
    expect(limits).toEqual([10_000]);
    expect(within(dialog).getByLabelText("Nome")).toHaveValue("Bia Inventada de Tal");
    expect(within(dialog).getByRole("button", { name: "Salvar" })).toBeEnabled();
  });

  it("keeps a sheet opened again when the discarded save ends late", async () => {
    const { held, release } = heldRequest();
    server.use(
      http.patch("*/api/contacts/:id", async () => {
        await held;
        return HttpResponse.json({ data: { ...contact, version: 4 } });
      }),
    );
    open();
    const first = await edit("Contato");
    await userEvent.type(within(first).getByLabelText("Nome"), " Um");
    await userEvent.click(within(first).getByRole("button", { name: "Salvar" }));
    await userEvent.keyboard("{Escape}");
    await press("Descartar");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    const second = await edit("Contato");
    await userEvent.type(within(second).getByLabelText("Nome"), " Dois");
    release();
    expect(await screen.findByText("Dados salvos.")).toBeInTheDocument();
    expect(within(second).getByLabelText("Nome")).toHaveValue("Bia Inventada Dois");
  });

  it("says that nothing was saved when the discarded change met a conflict", async () => {
    const { held, release } = heldRequest();
    server.use(http.patch("*/api/contacts/:id", () => held.then(() => refuse(409, "Mudou", null, "conflict"))));
    open();
    const dialog = await edit("Contato");
    await userEvent.type(within(dialog).getByLabelText("Nome"), " de Tal");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    await userEvent.keyboard("{Escape}");
    await userEvent.click(await screen.findByRole("button", { name: "Descartar" }));
    await waitFor(() => expect(dialog).not.toBeInTheDocument());
    release();
    expect(await screen.findByText(/^Sua alteração não foi salva/)).toBeInTheDocument();
    expect(screen.getByText("O envio de “Editar Contato” falhou depois que você fechou.")).toBeInTheDocument();
  });

  it("refuses a birth date in the future", async () => {
    contact = { ...bia, birth_date: businessDate(1) };
    open();
    const dialog = await edit("Sobre a pessoa");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("Informe uma data que já passou.")).toBeInTheDocument();
    expect(changes).toEqual([]);
  });

  it("does not overwrite someone else's change, and reloads on request", async () => {
    server.use(http.patch("*/api/contacts/:id", () => refuse(409, "Mudou", null, "conflict"), { once: true }));
    open();
    const dialog = await edit("Contato");
    const name = () => within(dialog).getByLabelText("Nome");
    await userEvent.type(name(), " de Tal");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    const reload = await within(dialog).findByRole("button", { name: "Recarregar" });
    expect(reload).toHaveAccessibleDescription("O que você digitou será perdido.");
    contact = { ...bia, name: "Bia Atualizada", version: 8 };
    await userEvent.click(reload);
    await waitFor(() => expect(name()).toHaveValue("Bia Atualizada"));
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(changes).toHaveLength(1));
    expect(changes[0]).toMatchObject({ version: 8, name: "Bia Atualizada" });
  });

  it.each([
    ["the text and the rest", "Texto do celular", true],
    ["only the rest", bia.notes ?? "", false],
  ])("keeps the notes typed here when the other device changed %s", async (_, notes, hasChanged) => {
    server.use(http.patch("*/api/contacts/:id", () => refuse(409, "Mudou", null, "conflict"), { once: true }));
    open();
    const dialog = within(await edit("Perfil e origem"));
    const field = () => dialog.getByLabelText("Anotações (opcional)");
    await userEvent.clear(field());
    await userEvent.type(field(), "Texto do computador");
    await userEvent.click(dialog.getByRole("button", { name: "Salvar" }));
    const reload = await dialog.findByRole("button", { name: "Recarregar" });
    expect(reload).toHaveAccessibleDescription("O que você digitou continua aqui.");
    await userEvent.selectOptions(dialog.getByLabelText("Base legal"), "consent");
    expect(reload).toHaveAccessibleDescription(
      "As anotações que você digitou continuam aqui. As outras mudanças serão perdidas.",
    );
    contact = { ...bia, notes, version: 8 };
    await userEvent.click(reload);
    await waitFor(() => expect(field()).toHaveFocus());
    expect(field()).toHaveValue("Texto do computador");
    expect(dialog.getByLabelText("Base legal")).toHaveValue(bia.legal_basis);
    expect(dialog.queryAllByText("Salvo agora")).toHaveLength(hasChanged ? 1 : 0);
    if (hasChanged) {
      expect(dialog.getByText(notes)).toBeInTheDocument();
      expect(field()).toHaveAccessibleDescription(/^Este texto mudou em outro lugar\./);
    }
    await userEvent.click(dialog.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(changes).toHaveLength(1));
    expect(changes[0]).toMatchObject({ version: 8, notes: "Texto do computador" });
  });

  it("does not offer Site as a source that a person can choose", async () => {
    open();
    const dialog = await edit("Perfil e origem");
    expect(within(dialog).getByRole("option", { name: "Anúncio" })).toBeInTheDocument();
    expect(within(dialog).queryByRole("option", { name: "Site" })).not.toBeInTheDocument();
  });

  it("saves only the labels that changed, before the rest", async () => {
    const order: unknown[] = [];
    server.use(
      http.patch("*/api/contacts/:id/labels", async ({ request }) => {
        order.push(await request.json(), changes.length);
        contact = { ...contact, labels: [launch] };
        return HttpResponse.json({ data: contact.labels });
      }),
    );
    open();
    const dialog = await edit("Perfil e origem");
    await userEvent.click(await within(dialog).findByRole("checkbox", { name: "VIP" }));
    await userEvent.click(within(dialog).getByRole("checkbox", { name: "Lançamento" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(changes).toHaveLength(1));
    expect(order).toEqual([{ add: [launch.id], remove: [vip.id] }, 0]);
    expect(changes[0]).not.toHaveProperty("labels");
    expect(await within(await section("Perfil e origem")).findByText("Lançamento")).toBeInTheDocument();
  });

  it("saves a chosen label when the list of labels is gone and did not come back", async () => {
    const sent: unknown[] = [];
    contact = { ...bia, labels: [] };
    server.use(
      http.patch("*/api/contacts/:id/labels", async ({ request }) => {
        sent.push(await request.json());
        return HttpResponse.json({ data: [launch, vip] });
      }),
    );
    const { client } = open();
    const dialog = await edit("Perfil e origem");
    await userEvent.click(await within(dialog).findByRole("checkbox", { name: "VIP" }));
    await userEvent.click(within(dialog).getByRole("checkbox", { name: "Lançamento" }));
    const list = client.getQueryCache().find({ queryKey: ["customers", "labels"] });
    act(() => list?.setState({ data: undefined, dataUpdatedAt: 0, error: new Error("lost"), status: "error" }));
    expect(await within(dialog).findByText("Não foi possível carregar.")).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(sent).toEqual([{ add: [vip.id, launch.id], remove: [] }]));
  });

  it("says once that a section has no data, and still lists every field with only one filled", async () => {
    const noAddress = { zip_code: null, street: null, number: null, complement: null, district: null, city: null, state: null };
    contact = { ...bia, ...noAddress, birth_date: null, age: null, marital_status: null };
    open();
    const address = within(await section("Endereço"));
    expect(address.getByText("Nada informado.")).toBeInTheDocument();
    expect(address.queryByText(/^(CEP|Rua|Não informado)$/)).not.toBeInTheDocument();
    const about = within(await section("Sobre a pessoa"));
    expect(about.getByText("Arquiteta")).toBeInTheDocument();
    expect(about.getAllByText("Não informado")).toHaveLength(2);
    await press("Editar Endereço");
    expect(await screen.findByRole("dialog", { name: "Editar Endereço" })).toBeInTheDocument();
  });

  it("goes to the section of the address, as the links of a deal ask", async () => {
    window.location.hash = "#endereco";
    open();
    await waitFor(() => expect(screen.getByRole("heading", { name: "Endereço" })).toHaveFocus());
    window.history.replaceState(null, "", "/");
  });

  it("says when the customer is gone or could not be loaded", async () => {
    server.use(http.get("*/api/contacts/:id", () => refuse(422), { once: true }));
    open();
    expect(await screen.findByText("Não foi possível carregar este cliente.")).toBeInTheDocument();
    server.use(http.get("*/api/contacts/:id", () => refuse(404, "Erro", null, "not_found")));
    await press("Tentar novamente");
    expect(await screen.findByRole("heading", { level: 1, name: "Não encontramos este cliente" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver clientes" })).toHaveAttribute("href", "/clientes");
  });
});

describe("submissions of the site", () => {
  const consent = (day: string, changes: Partial<components["schemas"]["ContactConsentDto"]> = {}) => ({
    accepted_at: `2026-12-${day}T15:00:00Z`,
    form_name: "Nome interno",
    consent_version: 2,
    page_url: "https://exemplo.com.br/imoveis?a=1",
    note: null,
    ...changes,
  });
  const serve = (rows: () => Response) => server.use(http.get("*/api/contacts/:id/consents", rows));

  it("says when and where each one came, with and without proof, and nothing internal", async () => {
    serve(() =>
      list([
        consent("23"),
        // Already the next day in UTC.
        consent("22", { accepted_at: "2026-12-23T01:00:00Z", page_url: null }),
        consent("20", { consent_version: null, note: "Nota da API" }),
      ]),
    );
    open();
    const profile = await section("Perfil e origem");
    const page = "Autorização pelo site em 23/12/2026, na página https://exemplo.com.br/imoveis?a=1.";
    expect(await within(profile).findByText(page)).toBeInTheDocument();
    expect(within(profile).getByText("Autorização pelo site em 22/12/2026.")).toBeInTheDocument();
    const unproven = within(profile).getByText("Autorização sem comprovante").closest("li");
    expect(unproven).toHaveTextContent(
      "Autorização sem comprovante · envio do site em 20/12/2026Não conseguimos comprovar qual texto esta pessoa viu. Use os dados desse envio só para responder ao que ela pediu.",
    );
    expect(within(profile).queryByRole("link")).not.toBeInTheDocument();
    expect(screen.queryByText(/Nome interno|Nota da API/)).not.toBeInTheDocument();
  });

  it("loads more and moves to the first new one", async () => {
    server.use(
      http.get("*/api/contacts/:id/consents", ({ request }) =>
        new URL(request.url).searchParams.get("page") === "2"
          ? list([consent("01")], 21, 2)
          : list(Array.from({ length: 20 }, (_, index) => consent(String(index + 2).padStart(2, "0"))), 21),
      ),
    );
    open();
    await press("Carregar mais");
    await waitFor(() => expect(screen.getByText(/^Autorização pelo site em 01\/12\/2026/)).toHaveFocus());
    expect(screen.queryByRole("button", { name: "Carregar mais" })).not.toBeInTheDocument();
  });

  it("says that it did not load, never that there was none, and tries again", async () => {
    serve(() => refuse(422));
    open();
    const profile = await section("Perfil e origem");
    expect(await within(profile).findByText("Não foi possível carregar os envios do site.")).toBeInTheDocument();
    expect(within(profile).getByText("Procedimentos para contrato")).toBeInTheDocument();
    serve(() => list([consent("23")]));
    await userEvent.click(within(profile).getByRole("button", { name: "Tentar novamente" }));
    expect(await within(profile).findByText(/^Autorização pelo site em 23/)).toBeInTheDocument();
    expect(within(profile).getByRole("heading", { name: "Perfil e origem" })).toHaveFocus();
  });
});

describe("documents", () => {
  it("reveals the CPF only when asked, and hides it after it changes", async () => {
    const revealed: unknown[] = [];
    server.use(
      http.post("*/api/contacts/:id/reveals", async ({ request }) => {
        revealed.push(await request.json());
        return HttpResponse.json({ data: { value: "52998224725" } });
      }),
    );
    open();
    const documents = await section("Documentos pessoais");
    expect(within(documents).getByText("•••.•••.•••-25")).toBeInTheDocument();
    expect(revealed).toEqual([]);
    await press("Mostrar CPF");
    expect(await within(documents).findByText("529.982.247-25")).toBeInTheDocument();
    expect(revealed).toEqual([{ field: "document" }]);

    const dialog = await edit("Documentos pessoais");
    await userEvent.type(within(dialog).getByLabelText("Órgão emissor"), "!");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(changes).toEqual([{ version: 3, rg_issuer: "SSP-GO!" }]));
    await waitFor(() => expect(screen.queryByText("529.982.247-25")).not.toBeInTheDocument());
  });

  it("goes from Alterar straight to the number, and names who already has it", async () => {
    server.use(
      http.patch("*/api/contacts/:id", () => refuse(422, "Este documento já está em outro cadastro.", "document")),
      http.post("*/api/contacts/searches", () => list([summary("caio", "Caio Exemplo")])),
    );
    open();
    await section("Documentos pessoais");
    await press("Alterar CPF");
    const dialog = await screen.findByRole("dialog", { name: "Editar Documentos pessoais" });
    const field = within(dialog).getByLabelText("CPF");
    await waitFor(() => expect(field).toHaveFocus());
    await userEvent.type(field, "52998224725");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    const owner = await within(dialog).findByRole("link", { name: "Caio Exemplo (abre em nova aba)" });
    expect(owner).toHaveAttribute("href", "/clientes/caio");
    await userEvent.type(field, "{Backspace}");
    expect(within(dialog).queryByRole("link", { name: /Caio/ })).not.toBeInTheDocument();
  });

  it("shows masked numbers and no files without the permission", async () => {
    open(assistant);
    const documents = await section("Documentos pessoais");
    expect(within(documents).getByText("•••.•••.•••-25")).toBeInTheDocument();
    expect(within(documents).getByText("Você não tem acesso aos documentos.")).toBeInTheDocument();
    expect(within(documents).queryByRole("button", { name: /^(Mostrar|Editar)/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "Arquivos" })).not.toBeInTheDocument();
    expect(screen.queryByRole("option", { name: "Arquivos" })).not.toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "Locações" })).not.toBeInTheDocument();
  });
});

describe("files", () => {
  const file = (id: string) => ({
    id,
    kind: "contract",
    file_name: `${id}.pdf`,
    content_type: "application/pdf",
    size_bytes: 1_572_864,
    created_at: "2026-12-01T15:00:00Z",
    contact_id: bia.id,
    deal_id: null as string | null,
  });
  let files: ReturnType<typeof file>[];
  const tab = { opener: {}, close: vi.fn(), location: { replace: vi.fn() } };

  beforeEach(() => {
    files = [file("primeiro"), file("segundo")];
    vi.stubGlobal("open", vi.fn(() => tab));
    tab.close.mockReset();
    tab.location.replace.mockReset();
    server.use(
      http.get("*/api/contact-documents", () => HttpResponse.json({ data: files })),
      http.delete("*/api/contact-documents/:id", ({ params }) => {
        const [gone] = files.filter(({ id }) => id === params.id);
        files = files.filter(({ id }) => id !== params.id);
        return HttpResponse.json({ data: gone });
      }),
    );
  });

  it("opens in a tab made by the click itself, and closes it when refused", async () => {
    server.use(
      http.post("*/api/contact-documents/:id/reveals", () =>
        HttpResponse.json({ data: { url: "https://arquivos.exemplo/assinado" } }),
      ),
    );
    open();
    expect(await within(await section("Arquivos")).findAllByText("1,5 MB")).toHaveLength(2);
    await press("Abrir primeiro.pdf (nova aba)");
    await waitFor(() => expect(tab.location.replace).toHaveBeenCalledWith("https://arquivos.exemplo/assinado"));
    expect(tab.opener).toBeNull();
    server.use(http.post("*/api/contact-documents/:id/reveals", () => refuse(502)));
    await press("Abrir primeiro.pdf (nova aba)");
    expect(await screen.findByText("Não foi possível abrir o arquivo.")).toBeInTheDocument();
    expect(tab.close).toHaveBeenCalledOnce();
  });

  it("removes a file after asking, with the focus on the next one", async () => {
    open();
    await section("Arquivos");
    await press("Remover primeiro.pdf");
    await userEvent.click(await screen.findByRole("button", { name: "Remover" }));
    expect(await screen.findByText("Arquivo removido.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByText("segundo.pdf", { selector: "p" }).closest("li")).toHaveFocus());
    expect(screen.queryByText("primeiro.pdf", { selector: "p" })).not.toBeInTheDocument();
  });

  it("counts a file as removed when only the answer was lost", async () => {
    server.use(
      http.delete("*/api/contact-documents/:id", ({ params }) => {
        files = files.filter(({ id }) => id !== params.id);
        return HttpResponse.error();
      }),
    );
    open();
    await section("Arquivos");
    await press("Remover primeiro.pdf");
    await userEvent.click(await screen.findByRole("button", { name: "Remover" }));
    expect(await screen.findByText("Arquivo removido.")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByText("primeiro.pdf", { selector: "p" })).not.toBeInTheDocument());
  });

  it.each([
    ["the customer", "contacts"],
    ["only the deal of the file", "deals"],
  ])("does not say that a file was removed when the list is empty because %s is not seen any more", async (_, gone) => {
    files = [{ ...file("primeiro"), deal_id: "venda" }];
    server.use(
      http.delete("*/api/contact-documents/:id", () => {
        files = [];
        server.use(http.get(`*/api/${gone}/:id`, () => refuse(404)));
        return HttpResponse.error();
      }),
    );
    open();
    await section("Arquivos");
    await press("Remover primeiro.pdf");
    await userEvent.click(await screen.findByRole("button", { name: "Remover" }));
    expect(await screen.findByText(/^Não deu para confirmar se o arquivo “primeiro.pdf” foi removido\./)).toBeInTheDocument();
    expect(screen.queryByText("Arquivo removido.")).not.toBeInTheDocument();
  });

  it("finds out that the customer is gone when a file is refused, and says that it was not sent", async () => {
    files = [];
    server.use(
      http.post("*/api/contact-documents", () => {
        server.use(http.get("*/api/contacts/:id", () => refuse(404, "Erro", null, "not_found")));
        return refuse(404, "Erro", null, "not_found");
      }),
    );
    open();
    const list = within(await section("Arquivos"));
    await userEvent.selectOptions(await list.findByLabelText("Tipo do documento"), "RG ou CNH");
    await userEvent.upload(
      list.getByLabelText("Arquivo", { selector: "input" }),
      new NodeFile(["%PDF"], "rg.pdf", { type: "application/pdf" }) as unknown as File,
    );
    expect(await screen.findByRole("heading", { level: 1, name: "Não encontramos este cliente" })).toBeInTheDocument();
    expect(await screen.findByText(/^O arquivo não foi enviado\. Não encontramos o registro/)).toBeInTheDocument();
  });

  it("says that a file may have been sent without waiting for the network to come back", async () => {
    files = [];
    server.use(
      http.post("*/api/contact-documents", () => {
        files = [file("chegou")];
        return HttpResponse.error();
      }),
    );
    const { client } = open();
    await within(await section("Arquivos")).findByLabelText("Tipo do documento");
    const back = loseNetworkIn(client, "*/api/contact-documents");
    await userEvent.selectOptions(await screen.findByLabelText("Tipo do documento"), "Contrato");
    await userEvent.upload(
      screen.getByLabelText("Arquivo", { selector: "input" }),
      new NodeFile(["%PDF"], "chegou.pdf", { type: "application/pdf" }) as unknown as File,
    );
    expect(await screen.findByText(/^Não deu para confirmar se o arquivo foi enviado\./)).toBeInTheDocument();
    expect(onlineManager.isOnline()).toBe(false);
    expect(screen.queryByRole("button", { name: "Cancelar envio" })).not.toBeInTheDocument();
    back();
    expect(await screen.findByText("chegou.pdf", { selector: "p" })).toBeInTheDocument();
  });

  it("reloads the list after a cancelled upload", async () => {
    files = [];
    vi.stubGlobal(
      "XMLHttpRequest",
      class {
        upload = {};
        onabort = () => {};
        open() {}
        setRequestHeader() {}
        send() {
          files = [file("chegou")];
        }
        abort() {
          this.onabort();
        }
      },
    );
    open();
    await userEvent.selectOptions(await within(await section("Arquivos")).findByLabelText("Tipo do documento"), "Contrato");
    await userEvent.upload(
      screen.getByLabelText("Arquivo", { selector: "input" }),
      new NodeFile(["%PDF"], "chegou.pdf", { type: "application/pdf" }) as unknown as File,
    );
    await waitFor(() => expect(files).toHaveLength(1));
    await press("Cancelar envio");
    expect(await screen.findByText("chegou.pdf", { selector: "p" })).toBeInTheDocument();
    vi.unstubAllGlobals();
  });
});

describe("deals, timeline and removal", () => {
  it("lists the deals with the stage and the role of this person in each, and opens none of them for it", async () => {
    const opened: string[] = [];
    const deal = {
      id: "negocio",
      property_title: null,
      stage_id: "visita",
      value_cents: 35_000_000,
      updated_at: "2026-12-01T15:00:00Z",
      contact_role: "seller",
    };
    const other = { ...deal, id: "outro", property_title: "Casa Inventada", value_cents: null, contact_role: "buyer" };
    server.use(
      http.get("*/api/deals", () => list([deal, other])),
      http.get("*/api/deals/:id", ({ params }) => {
        opened.push(String(params.id));
        return refuse(404);
      }),
      http.get("*/api/stages", () => HttpResponse.json({ data: [{ id: "visita", name: "Visita", kind: "open" }] })),
    );
    open();
    const deals = await section("Negócios");
    expect(await within(deals).findByText("Visita · Vendedor")).toBeInTheDocument();
    expect(within(deals).getByText("Visita · Comprador")).toBeInTheDocument();
    expect(within(deals).getByRole("link", { name: "Negócio" })).toHaveAttribute("href", "/negocios/negocio");
    expect(within(deals).getByText("R$ 350.000,00")).toBeInTheDocument();
    expect(opened).toEqual([]);
  });

  it("reads the timeline again when it is not known whether a conversation was saved", async () => {
    let saved = false;
    const note = { id: "nota", type: "record", version: 1, kind: "note", text: "Combinou a visita", occurred_at: "2026-12-01T15:00:00Z" };
    server.use(
      http.get("*/api/contacts/:id/timeline", () => list(saved ? [note] : [])),
      http.post("*/api/activities", () => {
        saved = true;
        return HttpResponse.error();
      }),
    );
    open();
    await section("Linha do tempo");
    await press("Registrar contato");
    await userEvent.type(await screen.findByLabelText("Detalhes (opcional)"), "Combinou");
    await press("Salvar");
    expect(await screen.findByText("Combinou a visita")).toBeInTheDocument();
  });

  it("says that the timeline is not up to date when reading it again fails too, and tries again", async () => {
    let reads = 0;
    server.use(
      http.get("*/api/contacts/:id/timeline", ({ request }) =>
        new URL(request.url).searchParams.has("type") && ++reads === 2 ? refuse(500) : list([]),
      ),
      http.post("*/api/activities", () => HttpResponse.error()),
    );
    open();
    const timeline = within(await section("Linha do tempo"));
    await timeline.findByText("Nenhum contato registrado ainda.");
    await press("Registrar contato");
    await userEvent.type(await screen.findByLabelText("Detalhes (opcional)"), "Combinou");
    await press("Salvar");
    expect(await timeline.findByText("Não foi possível atualizar.")).toBeInTheDocument();
    expect(timeline.getByText("Nenhum contato registrado ainda.")).toBeInTheDocument();
    await userEvent.click(timeline.getByText("Tentar novamente"), { pointerEventsCheck: 0 });
    await waitFor(() => expect(timeline.queryByText("Não foi possível atualizar.")).not.toBeInTheDocument());
    expect(reads).toBe(3);
  });

  it("says that the follow-ups are not up to date when reading them again fails too", async () => {
    let lost = false;
    server.use(
      http.get("*/api/follow-ups", () => (lost ? refuse(500) : list([]))),
      http.post("*/api/follow-ups", () => {
        lost = true;
        return HttpResponse.error();
      }),
    );
    open();
    const followUps = within(await section("Follow-ups"));
    await followUps.findByText("Nenhuma próxima ação.");
    await press("Novo follow-up");
    await userEvent.type(await screen.findByLabelText("O que fazer?"), "Ligar");
    await press("Amanhã");
    await screen.findByText(/\(você\)$/);
    await press("Salvar");
    expect(await followUps.findByText("Não foi possível atualizar.")).toBeInTheDocument();
    expect(followUps.getByText("Tentar novamente")).toBeInTheDocument();
  });

  it("registers a conversation about this customer", async () => {
    const registered: unknown[] = [];
    server.use(
      http.post("*/api/activities", async ({ request }) => {
        registered.push(await request.json());
        return HttpResponse.json({ data: {} }, { status: 201 });
      }),
    );
    open();
    await section("Linha do tempo");
    await press("Registrar contato");
    await userEvent.type(await screen.findByLabelText("Detalhes (opcional)"), "Combinou a visita");
    await press("Salvar");
    expect(await screen.findByText("Registro salvo.")).toBeInTheDocument();
    expect(registered).toEqual([
      expect.objectContaining({ contact_id: bia.id, kind: "call", text: "Combinou a visita" }),
    ]);
  });

  describe("the notice of a conversation", () => {
    async function record() {
      const followUps: unknown[] = [];
      server.use(
        http.post("*/api/activities", () => HttpResponse.json({ data: {} }, { status: 201 })),
        http.post("*/api/follow-ups", async ({ request }) => {
          followUps.push(await request.json());
          return HttpResponse.json({ data: {} }, { status: 201 });
        }),
      );
      open();
      await section("Linha do tempo");
      await press("Registrar contato");
      await press("Salvar");
      await screen.findByText("Registro salvo.");
      await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
      return followUps;
    }

    it("leads to the next follow-up, with the customer chosen, and gives the focus back", async () => {
      const followUps = await record();
      await press("Marcar follow-up");
      const sheet = within(await screen.findByRole("dialog", { name: "Novo follow-up" }));
      expect(sheet.getByText(bia.name)).toBeInTheDocument();
      await userEvent.type(sheet.getByLabelText("O que fazer?"), "Enviar a planta");
      await press("Amanhã");
      await sheet.findByText(/\(você\)$/);
      await press("Salvar");
      await waitFor(() => expect(followUps).toMatchObject([{ contact_id: bia.id, action: "Enviar a planta" }]));
      await waitFor(() => expect(screen.getByRole("button", { name: "Registrar contato" })).toHaveFocus());
    });

    it("takes the place of no other sheet, and waits for it to close", async () => {
      await record();
      const sheet = await edit("Contato");
      await userEvent.type(within(sheet).getByLabelText("Nome"), " Silva");
      fireEvent.click(screen.getByText("Marcar follow-up"));
      expect(
        await screen.findByText("Salve ou feche o que está aberto antes de marcar o follow-up."),
      ).toBeInTheDocument();
      expect(within(sheet).getByLabelText("Nome")).toHaveValue(`${bia.name} Silva`);
      expect(screen.queryByRole("dialog", { name: "Novo follow-up" })).not.toBeInTheDocument();
      await press("Cancelar");
      await press("Descartar");
      await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
      await press("Marcar follow-up");
      expect(await screen.findByRole("dialog", { name: "Novo follow-up" })).toBeInTheDocument();
    });

    it("leaves with the page", async () => {
      await record();
      await hidePage(true);
      await waitFor(() => expect(screen.queryByText("Marcar follow-up")).not.toBeInTheDocument());
    });
  });

  it("edits an entry with the version that was read", async () => {
    const changes: unknown[] = [];
    const entry = {
      id: "nota",
      type: "record",
      version: 3,
      kind: "note",
      text: "Gosta de varanda",
      occurred_at: "2026-12-01T15:00:00Z",
      can_edit: true,
    };
    server.use(
      http.get("*/api/contacts/:id/timeline", () => list([entry])),
      http.put("*/api/activities/nota", async ({ request }) => {
        changes.push(await request.json());
        return HttpResponse.json({ data: {} });
      }),
    );
    open();
    await userEvent.click(await screen.findByRole("button", { name: /^Editar: / }));
    await userEvent.type(await screen.findByLabelText("Detalhes"), "!");
    await press("Salvar");
    expect(await screen.findByText("Registro salvo.")).toBeInTheDocument();
    expect(changes).toMatchObject([{ version: 3, text: "Gosta de varanda!" }]);
  });

  it.each([
    ["removed when it is not in the whole timeline", true],
    ["maybe removed when it is on a later page", false],
  ])("takes a record whose removal had no answer as %s", async (_, works) => {
    const entry = { type: "record", version: 1, kind: "note", occurred_at: "2026-12-01T15:00:00Z", can_edit: true };
    const note = { ...entry, id: "nota", text: "Gosta de varanda" };
    let isLost = false;
    server.use(
      http.get("*/api/contacts/:id/timeline", ({ request }) => {
        const page = Number(new URL(request.url).searchParams.get("page"));
        if (!isLost) return list([note]);
        const data = page === 1 ? [{ ...entry, id: "outra", text: "Outra" }] : works ? [] : [note];
        return HttpResponse.json({ data, meta: { page, per_page: 100, total: 101 } });
      }),
      http.delete("*/api/activities/nota", () => {
        isLost = true;
        return HttpResponse.error();
      }),
    );
    open();
    await press(/^Remover: /);
    await press("Remover");
    const said = works
      ? "Registro removido."
      : "Não deu para confirmar se o registro de 01/12/2026 foi removido. Verifique sua conexão e confira a linha do tempo antes de repetir.";
    expect(await screen.findByText(said)).toBeInTheDocument();
  });

  it("does not say that a record was removed when only its deal is not seen any more", async () => {
    const deal = { id: "venda", property_title: "Casa Inventada" };
    const note = { type: "record", version: 1, kind: "note", occurred_at: "2026-12-01T15:00:00Z", can_edit: true, id: "nota", text: "Oi", deal };
    let rows = [note];
    server.use(
      http.get("*/api/contacts/:id/timeline", () => list(rows)),
      http.get("*/api/deals/venda", () => refuse(404)),
      http.delete("*/api/activities/nota", () => {
        rows = [];
        return HttpResponse.error();
      }),
    );
    open();
    await press(/^Remover: /);
    await press("Remover");
    expect(await screen.findByText(/^Não deu para confirmar se o registro de 01\/12\/2026 foi removido\./)).toBeInTheDocument();
    expect(screen.queryByText("Registro removido.")).not.toBeInTheDocument();
  });

  it("keeps the sheet opened after a save that was left behind", async () => {
    let answer = () => {};
    const answered = new Promise<void>((resolve) => (answer = resolve));
    const entry = { type: "record", version: 3, text: null, occurred_at: "2026-12-01T15:00:00Z", can_edit: true };
    server.use(
      http.get("*/api/contacts/:id/timeline", () =>
        list([
          { ...entry, id: "visita", kind: "visit" },
          { ...entry, id: "ligacao", kind: "call" },
        ]),
      ),
      http.put("*/api/activities/visita", async () => {
        await answered;
        return HttpResponse.json({ data: {} });
      }),
    );
    open();
    await userEvent.click(await screen.findByRole("button", { name: /^Editar: Visita/ }));
    await userEvent.type(await screen.findByLabelText("Detalhes (opcional)"), "Primeiro");
    await press("Salvar");
    await press("Cancelar");
    await press("Descartar");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await userEvent.click(screen.getByRole("button", { name: /^Editar: Ligação/ }));
    await userEvent.type(await screen.findByLabelText("Detalhes (opcional)"), "Segundo");
    answer();
    expect(await screen.findByText("Registro salvo.")).toBeInTheDocument();
    expect(screen.getByRole("dialog", { name: "Editar registro" })).toHaveAttribute("data-state", "open");
    expect(screen.getByLabelText("Detalhes (opcional)")).toHaveValue("Segundo");
  });

  it("keeps a new record being typed when the one before it is saved late", async () => {
    let answer = () => {};
    const answered = new Promise<void>((resolve) => (answer = resolve));
    server.use(
      http.post("*/api/activities", async () => {
        await answered;
        return HttpResponse.json({ data: {} }, { status: 201 });
      }),
    );
    open();
    await section("Linha do tempo");
    await press("Registrar contato");
    await userEvent.type(await screen.findByLabelText("Detalhes (opcional)"), "Primeiro");
    await press("Salvar");
    await press("Cancelar");
    await press("Descartar");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await press("Registrar contato");
    await userEvent.type(await screen.findByLabelText("Detalhes (opcional)"), "Segundo");
    answer();
    expect(await screen.findByText("Registro salvo.")).toBeInTheDocument();
    expect(screen.getByRole("dialog", { name: "Registrar contato" })).toHaveAttribute("data-state", "open");
    expect(screen.getByLabelText("Detalhes (opcional)")).toHaveValue("Segundo");
  });

  it("one failing block leaves the rest of the page alone", async () => {
    server.use(http.get("*/api/deals", () => refuse(422)));
    open();
    expect(await within(await section("Negócios")).findByText("Não foi possível carregar.")).toBeInTheDocument();
    expect(await within(await section("Arquivos")).findByText("Nenhum arquivo.")).toBeInTheDocument();
  });

  it("has in the block of privacy, besides what opens it, only the removal", async () => {
    open();
    const block = await section("Dados e privacidade");

    expect((await within(block).findAllByRole("button")).map((button) => button.textContent)).toEqual(["", "Remover cliente"]);
  });

  it.each([
    ["owner and admin", [...broker, "customer:manage"], "dá para restaurar em Clientes removidos", /Para apagar de vez, use Anonimizar, aqui na ficha ou depois em Clientes removidos\.$/],
    ["the others", broker, "só o titular e os administradores podem restaurar", /Só o titular e os administradores podem apagar de vez\.$/],
  ])("tells %s that a removed customer is still kept", async (_, permissions, restores, how) => {
    open(permissions);
    await press("Remover cliente");
    const question = await screen.findByRole("alertdialog", { name: "Remover Bia Inventada?" });
    expect(question).toHaveAccessibleDescription(
      expect.stringContaining(
        `O cadastro sai das listas, e ${restores}. Os follow-ups deste cliente saem da Agenda. Os dados continuam guardados. `,
      ),
    );
    expect(question).toHaveAccessibleDescription(how);
  });

  it.each([
    ["someone else", "membro-caio", "Pedir para apagar"],
    ["the reader", "membro-ana", "Anonimizar"],
  ])("points to the way of erasing a customer that %s brought", async (_, owner_id, action) => {
    contact = { ...bia, origin: { owner_id, ownership: "broker", changed_by_others: [], repeated: [] } };
    open([...broker, "customer:manage"]);
    await press("Remover cliente");
    const question = await screen.findByRole("alertdialog", { name: "Remover Bia Inventada?" });
    await waitFor(() =>
      expect(question).toHaveAccessibleDescription(new RegExp(`use ${action}, aqui na ficha ou depois em Clientes removidos`)),
    );
  });

  it.each([
    "Este cliente tem negócios ou arquivos, e o cadastro precisa ficar. Se ele está repetido, o titular ou um administrador pode unir os cadastros.",
    "Este cliente foi trazido por outra pessoa. Só ela pode remover.",
  ])("explains a refused removal with the reason of the API, and leaves after one that worked: %s", async (reason) => {
    server.use(http.delete("*/api/contacts/:id", () => refuse(409, reason, null, "refused"), { once: true }));
    open();
    await section("Dados e privacidade");
    const remove = async () => {
      await press("Remover cliente");
      expect(await screen.findByText("Remover Bia Inventada?")).toBeInTheDocument();
      await press("Remover");
    };
    await remove();
    expect(await screen.findByText(reason)).toBeInTheDocument();
    expect(replace).not.toHaveBeenCalled();
    server.use(http.delete("*/api/contacts/:id", () => HttpResponse.json({ data: bia })));
    await remove();
    await waitFor(() => expect(replace).toHaveBeenCalledWith("/clientes"));
  });

  it("does not say that it was removed when a second try finds nothing, and leaves nothing of it", async () => {
    server.use(http.delete("*/api/contacts/:id", () => HttpResponse.error(), { once: true }));
    const { client, unmount } = open();
    await section("Dados e privacidade");
    const remove = async () => {
      await press("Remover cliente");
      await press("Remover");
    };
    await remove();
    const doubt = "Não deu para confirmar se o cliente foi removido. Verifique sua conexão e confira o cliente antes de repetir.";
    expect(await screen.findByText(doubt)).toBeInTheDocument();
    expect(replace).not.toHaveBeenCalled();
    server.use(http.delete("*/api/contacts/:id", () => refuse(404, "Não encontrado", null, "not_found")));
    await remove();
    expect(await screen.findByText("Não encontramos este cliente. Ele pode já ter sido removido ou ter saído da sua lista.")).toBeInTheDocument();
    expect(screen.queryByText("Cliente removido.")).not.toBeInTheDocument();
    expect(replace).toHaveBeenCalledWith("/clientes");
    unmount();
    expect(client.getQueryData(["customers", "contact", bia.id])).toBeUndefined();
  });

  it("tells whoever left the page that the customer may have been removed, once, and says the same on the way back", async () => {
    let fail = () => {};
    const held = new Promise<void>((resolve) => (fail = resolve));
    server.use(http.delete("*/api/contacts/:id", () => held.then(() => refuse(500, "x", null, "internal"))));
    open();
    await section("Dados e privacidade");
    await press("Remover cliente");
    await press("Remover");
    await hidePage(true);
    fail();
    const doubt = "Não deu para confirmar se o cliente foi removido. Confira o cliente antes de repetir.";
    await waitFor(() => expect(screen.getAllByText(doubt).filter((text) => text.closest("[data-sonner-toast]"))).toHaveLength(1));
    expect(screen.queryByText(/falhou/)).not.toBeInTheDocument();
    expect(replace).not.toHaveBeenCalled();
    await hidePage(false);
    expect(within(await section("Dados e privacidade")).getByRole("alert")).toHaveTextContent(doubt);
  });

  it("finds out that the customer is gone when the answer of the removal is lost", async () => {
    server.use(
      http.delete("*/api/contacts/:id", () => {
        server.use(http.get("*/api/contacts/:id", () => refuse(404, "Não encontrado", null, "not_found")));
        return HttpResponse.error();
      }),
    );
    const { client } = open();
    await section("Dados e privacidade");
    await press("Remover cliente");
    await press("Remover");
    expect(await screen.findByText("Não encontramos este cliente. Ele pode já ter sido removido ou ter saído da sua lista.")).toBeInTheDocument();
    expect(replace).toHaveBeenCalledWith("/clientes");
    expect(client.getQueryData(["customers", "contact", bia.id])).toBeUndefined();
  });
});

describe("privacy", () => {
  const owner = [...broker, "customer:manage"];

  it("is offered only to owner and admin", async () => {
    const { unmount } = open();
    await section("Dados e privacidade");
    expect(screen.queryByText("Privacidade")).not.toBeInTheDocument();
    unmount();
    open(owner);
    expect(await screen.findByText("Privacidade")).toBeInTheDocument();
  });

  it("goes from a CPF of another record straight to the merge, only for who can merge", async () => {
    server.use(
      http.patch("*/api/contacts/:id", () => refuse(422, "Este documento já está em outro cadastro.", "document")),
      http.post("*/api/contacts/searches", () => list([summary("caio", "Caio Exemplo")])),
    );
    const { unmount } = open();
    const typeTaken = async () => {
      await section("Documentos pessoais");
      await press("Alterar CPF");
      const dialog = await screen.findByRole("dialog", { name: "Editar Documentos pessoais" });
      await userEvent.type(within(dialog).getByLabelText("CPF"), "52998224725");
      await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
      await within(dialog).findByRole("link", { name: /Caio Exemplo/ });
    };
    await typeTaken();
    expect(screen.queryByRole("button", { name: "Unir cadastros" })).not.toBeInTheDocument();
    unmount();
    open(owner);
    await typeTaken();
    await press("Unir cadastros");
    expect(await screen.findByText("Privacidade Caio Exemplo")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("shows only the date and the deals of an anonymized person", async () => {
    contact = {
      ...bia,
      name: "Pessoa removida",
      whatsapp: "",
      email: null,
      document: null,
      notes: null,
      anonymized_on: "2026-12-22",
    };
    const { client } = open(owner);
    client.setQueryData(["customers", "timeline", "contact", bia.id], "texto antigo");
    expect(await screen.findByRole("heading", { level: 1, name: "Pessoa removida" })).toBeInTheDocument();
    expect(screen.getByText("Os dados foram apagados a pedido, em 22/12/2026.")).toBeInTheDocument();
    expect(await within(await section("Negócios")).findByText("Nenhum negócio ainda.")).toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "Linha do tempo" })).not.toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "Dados e privacidade" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Novo negócio" })).not.toBeInTheDocument();
    expect(client.getQueryData(["customers", "timeline", "contact", bia.id])).toBeUndefined();
  });
});

describe("a record the API does not give any more", () => {
  const unsaved = "O que você digitou não foi salvo.";
  const elsewhere = ["customers", "contact", "outro"];

  async function readAgain(status: number, code: string, types = true) {
    const { client } = open();
    await edit("Contato");
    if (types) await userEvent.type(within(screen.getByRole("dialog")).getByLabelText("Nome"), " de Tal");
    client.setQueryData(elsewhere, { name: "Leo Teste" });
    server.use(http.get("*/api/contacts/:id", () => refuse(status, "Recusado", null, code)));
    await act(() => client.refetchQueries({ queryKey: ["customers", "contact", bia.id] }));
    return client;
  }

  it.each([
    [404, "not_found", "Não encontramos este cliente"],
    [403, "forbidden", "Acesso não permitido"],
  ])("leaves nothing of it on the page (%s), says that the text was lost and goes to the title", async (status, code, title) => {
    const client = await readAgain(status, code);
    const heading = await screen.findByRole("heading", { level: 1, name: title });
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(document.documentElement).not.toHaveTextContent(bia.name);
    expect(document.title).not.toContain(bia.name);
    expect(screen.getByRole("link", { name: "Ver clientes" })).toBeInTheDocument();
    expect(await screen.findByText(unsaved)).toBeInTheDocument();
    expect(client.getQueryData(elsewhere)).toBeUndefined();
    await waitFor(() => expect(heading).toHaveFocus());
  });

  it("says nothing about text when none was typed", async () => {
    await readAgain(403, "forbidden", false);
    expect(await screen.findByRole("heading", { level: 1, name: "Acesso não permitido" })).toBeInTheDocument();
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
    expect(screen.queryByText(unsaved)).not.toBeInTheDocument();
  });

  it("keeps the page and the text while only the new terms are asked", async () => {
    await readAgain(403, "terms_outdated");
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    expect(within(screen.getByRole("dialog")).getByLabelText("Nome")).toHaveDisplayValue(/ de Tal$/);
    expect(screen.queryByText("Acesso não permitido")).not.toBeInTheDocument();
  });

  const readOnceMore = async (client: Awaited<ReturnType<typeof readAgain>>, answer: () => Response) => {
    server.use(http.get("*/api/contacts/:id", answer));
    await act(() => client.refetchQueries({ queryKey: ["customers", "contact", bia.id] }));
  };

  it.each([
    ["403, then a failure", 403, "forbidden", () => refuse(500, "Recusado", null, "internal")],
    ["403, then new terms", 403, "forbidden", () => refuse(403, "Recusado", null, "terms_outdated")],
    ["404, then no network", 404, "not_found", () => HttpResponse.error()],
  ] as const)("does not bring it back after the refusal (%s)", async (_, status, code, next) => {
    const client = await readAgain(status, code);
    await waitFor(() => expect(client.getQueryData(["customers", "contact", bia.id])).toBeUndefined());
    await readOnceMore(client, next);
    expect(await screen.findByText("Não foi possível carregar este cliente.")).toBeInTheDocument();
    expect(document.documentElement).not.toHaveTextContent(bia.name);
    expect(document.title).not.toContain(bia.name);
    expect(client.getQueryData(["customers", "contact", bia.id])).toBeUndefined();
  });

  it("shows it again when the API gives it again", async () => {
    const client = await readAgain(403, "forbidden");
    await screen.findByRole("heading", { level: 1, name: "Acesso não permitido" });
    await readOnceMore(client, () => HttpResponse.json({ data: contact }));
    expect(await screen.findByRole("heading", { level: 1, name: bia.name })).toBeInTheDocument();
  });

  it("keeps the page and the text on a failure, and on a refusal that the API did not write", async () => {
    const client = await readAgain(500, "internal");
    await readOnceMore(client, () => HttpResponse.json({}, { status: 403 }));
    await readOnceMore(client, () => HttpResponse.json({}, { status: 404 }));
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    expect(client.getQueryData(elsewhere)).toBeDefined();
    expect(screen.queryByText(unsaved)).not.toBeInTheDocument();
  });

  it("forgets the other pages once for each refusal", async () => {
    const client = await readAgain(403, "forbidden");
    await screen.findByRole("heading", { level: 1, name: "Acesso não permitido" });
    client.setQueryData(elsewhere, { name: "Leo Teste" });
    await readOnceMore(client, () => refuse(403, "Recusado", null, "forbidden"));
    await hidePage(true);
    await hidePage(false);
    expect(client.getQueryData(elsewhere)).toBeDefined();
  });

  it("only reads the lists again when the link is old", async () => {
    server.use(http.get("*/api/contacts/:id", async () => {
      await new Promise((resolve) => setTimeout(resolve, 20));
      return refuse(404, "Recusado", null, "not_found");
    }));
    const { client } = open();
    client.setQueryData(elsewhere, { name: "Leo Teste" });
    expect(await screen.findByRole("heading", { level: 1, name: "Não encontramos este cliente" })).toBeInTheDocument();
    await waitFor(() => expect(client.getQueryState(elsewhere)?.isInvalidated).toBe(true));
    expect(client.getQueryData(elsewhere)).toBeDefined();
  });

  it("does not take the draft of the assistant for text of the page", async () => {
    const draft = document.createElement("form");
    draft.setAttribute("data-dirty", "true");
    document.body.append(draft);
    onTestFinished(() => draft.remove());
    await readAgain(403, "forbidden", false);
    await screen.findByRole("heading", { level: 1, name: "Acesso não permitido" });
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
    expect(screen.queryByText(unsaved)).not.toBeInTheDocument();
  });

  it("stays as it is, with the focus where it was, while it reads again", async () => {
    const client = await readAgain(403, "forbidden", false);
    const link = await screen.findByRole("link", { name: "Ver clientes" });
    await waitFor(() => expect(client.getQueryData(["customers", "contact", bia.id])).toBeUndefined());
    await act(() => new Promise((resolve) => setTimeout(resolve, 20)));
    link.focus();
    const { held, release } = heldRequest();
    server.use(http.get("*/api/contacts/:id", () => held.then(() => refuse(403, "Recusado", null, "forbidden"))));
    let reading = Promise.resolve();
    await act(async () => {
      reading = client.refetchQueries({ queryKey: ["customers", "contact", bia.id] });
      await new Promise((resolve) => setTimeout(resolve, 20));
    });
    expect(client.isFetching({ queryKey: ["customers", "contact", bia.id] })).toBe(1);
    expect(screen.getByRole("heading", { level: 1, name: "Acesso não permitido" })).toBeInTheDocument();
    expect(link).toHaveFocus();
    release();
    await act(() => reading);
    expect(link).toHaveFocus();
  });

  it.each([
    ["only typed", undefined, 1, 0],
    ["saved meanwhile", () => HttpResponse.json({ data: bia }), 0, 0],
    ["refused by a failure meanwhile", () => refuse(500), 0, 1],
  ] as const)("says one thing of a sheet left behind that comes back without the record: %s", async (_, answer, losses, failures) => {
    const { client } = open();
    await edit("Contato");
    await userEvent.type(within(screen.getByRole("dialog")).getByLabelText("Nome"), " de Tal");
    await userEvent.tab();
    const { held, release } = heldRequest();
    if (answer) {
      server.use(http.patch("*/api/contacts/:id", () => held.then(answer)));
      await userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Salvar" }));
    }
    await hidePage(true);
    release();
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
    client.removeQueries({ queryKey: ["customers"], type: "inactive" });
    await hidePage(false);
    expect(await screen.findByRole("heading", { level: 1, name: bia.name })).toBeInTheDocument();
    expect(screen.queryAllByText(unsaved)).toHaveLength(losses);
    expect(screen.queryAllByText(/ pode ter sido salvo\. /)).toHaveLength(failures);
  });

  it("shows nothing of a page left behind once the role changed, also when the reading fails", async () => {
    const { client } = renderSignedIn(
      <><CustomersWatch /><PageLeftBehind><ContactPage id={bia.id} PrivacyActions={PrivacyActions} /></PageLeftBehind></>,
      broker,
      "agency",
    );
    await screen.findByRole("heading", { level: 1, name: bia.name });
    await hidePage(true);
    await act(async () => {
      client.setQueryData<components["schemas"]["CurrentUserDto"]>(currentUserKey, (user) =>
        user?.workspace ? { ...user, workspace: { ...user.workspace, role: "assistant" } } : undefined,
      );
      await new Promise((resolve) => setTimeout(resolve, 20));
    });
    server.use(http.get("*/api/*", () => refuse(500)), http.get("*/api/*/*", () => refuse(500)));
    await hidePage(false);
    expect(await screen.findByText("Não foi possível carregar este cliente.")).toBeInTheDocument();
    expect(document.body).not.toHaveTextContent(bia.name);
  });

  it("says only that nothing was saved when the click still waited for a list", async () => {
    server.use(http.get("*/api/deals", () => new Promise<never>(() => {})));
    const { client } = open();
    await press("Novo follow-up");
    await userEvent.type(await screen.findByLabelText("O que fazer?"), "Ligar para Bia");
    await press("Amanhã");
    await userEvent.tab();
    await userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Salvar" }));
    expect(await screen.findByRole("button", { name: "Salvando…" })).toBeInTheDocument();
    window.history.pushState(null, "", "/clientes");
    onTestFinished(() => window.history.replaceState(null, "", "/"));
    await hidePage(true);
    client.removeQueries({ queryKey: ["customers"], type: "inactive" });
    await hidePage(false);
    expect(await screen.findByText(/^Nada foi salvo/)).toBeInTheDocument();
    expect(await screen.findByRole("heading", { level: 1, name: bia.name })).toBeInTheDocument();
    expect(screen.queryByText(unsaved)).not.toBeInTheDocument();
  });
});

it("shows that it is loading while the first reading waits for the network", async () => {
  onTestFinished(() => onlineManager.setOnline(true));
  onlineManager.setOnline(false);
  open();
  expect(await screen.findByText("Carregando…")).toBeInTheDocument();
  expect(screen.queryByText("Não foi possível atualizar.")).not.toBeInTheDocument();
});

it("shows the last three contacts registered by hand, and the whole timeline when asked", async () => {
  const asked: string[] = [];
  server.use(
    http.get("*/api/contacts/:id/timeline", ({ request }) => {
      asked.push(new URL(request.url).search);
      return list([]);
    }),
  );
  open();

  expect(await screen.findByText("Nenhum contato registrado ainda.")).toBeVisible();
  expect(asked.some((search) => search.includes("per_page=3") && search.includes("type=record"))).toBe(true);

  await userEvent.click(screen.getByRole("button", { name: "Ver tudo" }));

  expect(await screen.findByText("Nada registrado ainda")).toBeVisible();
  expect(screen.getByRole("button", { name: "Ver só os últimos" })).toHaveFocus();
});

describe("closed rows", () => {
  const open_ = () =>
    renderSignedIn(<ContactPage id={bia.id} PrivacyActions={PrivacyActions} />, broker);
  const row = async (name: string) =>
    screen.findByRole("button", { name: new RegExp(`^${name}`), expanded: false });

  it("say what there is, never a number of a document, a street or a note", async () => {
    open_();

    expect(await row("Contato")).toHaveAccessibleName("Contato Telefone e e-mail");
    expect(await row("Documentos pessoais")).toHaveAccessibleName("Documentos pessoais CPF guardado · RG guardado");
    expect(await row("Sobre a pessoa")).toHaveAccessibleName("Sobre a pessoa Informado");
    expect(await row("Endereço")).toHaveAccessibleName("Endereço Centro, Goiânia");
    expect((await row("Perfil e origem")).getAttribute("aria-labelledby")).toContain("perfil");
    expect(await row("Perfil e origem")).not.toHaveAccessibleName(/varanda/);
    expect(await row("Perfil e origem")).toHaveAccessibleName(/tem anotações/);
  });

  it("say on the closed row that a block could not be read, and never that it is empty", async () => {
    server.use(http.get("*/api/contact-documents", () => refuse(500)));
    open_();

    await waitFor(async () => expect(await row("Arquivos")).toHaveAccessibleName("Arquivos Não carregou"));
  });

  it("warn on the closed row of an authorization of the site with no proof", async () => {
    server.use(http.get("*/api/contacts/:id/consents", () => list([{ accepted_at: "2026-12-01T15:00:00Z", consent_version: null }])));
    open_();

    await waitFor(async () => expect(await row("Perfil e origem")).toHaveAccessibleName(/Autorização sem comprovante/));
  });

  it("mask a shown CPF again after the row is closed", async () => {
    server.use(http.post("*/api/contacts/:id/reveals", () => HttpResponse.json({ data: { value: "52998224725" } })));
    open_();
    await userEvent.click(await row("Documentos pessoais"));
    await userEvent.click(screen.getByRole("button", { name: "Mostrar CPF" }));
    expect(await screen.findByText("529.982.247-25")).toBeVisible();

    const toggle = screen.getByRole("button", { name: /^Documentos pessoais/ });
    await userEvent.click(toggle);
    await userEvent.click(toggle);

    expect(screen.queryByText("529.982.247-25")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Mostrar CPF" })).toBeVisible();
  });

  it("open the row of a removal that is refused after everything was closed", async () => {
    let answer = () => {};
    const held = new Promise<void>((resolve) => (answer = resolve));
    server.use(
      http.delete("*/api/contacts/:id", async () => {
        await held;
        return refuse(409, "Este cliente tem negócios.", null, "refused");
      }),
    );
    open_();
    await userEvent.click(await row("Dados e privacidade"));
    await userEvent.click(screen.getByRole("button", { name: "Remover cliente" }));
    await userEvent.click(await screen.findByRole("button", { name: "Remover" }));
    await userEvent.click(screen.getByRole("button", { name: "Abrir tudo" }));
    await userEvent.click(screen.getByRole("button", { name: "Fechar tudo" }));
    answer();

    expect(await screen.findByText("Este cliente tem negócios.")).toBeVisible();
    expect(screen.getByRole("button", { name: /^Dados e privacidade/ })).toHaveAttribute("aria-expanded", "true");
  });
});
