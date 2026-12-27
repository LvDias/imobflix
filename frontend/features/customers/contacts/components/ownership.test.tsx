import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { PrivacyActions } from "@/features/customers/privacy/components/privacy-actions";
import { member, renderSignedIn, serveMembers } from "@/features/customers/shared/components/test-support";
import { dropNoticesWithData } from "@/components/shared/lasting-notice";
import type { components } from "@/lib/api/schema";
import { heldRequest } from "@/test/late-failure";
import { server } from "@/test/server";
import "@/test/nothing-seen";
import { ContactPage } from "./contact-page";
import { ContactsPage } from "./contacts-page";
import { ReviewsPage } from "./reviews-page";
import { bia, list, refuse, serveRecord, summary } from "./test-support";
import { openRowsWhenShown } from "@/features/customers/shared/components/open-rows";

vi.mock("next/navigation", () => ({ useRouter: () => ({ replace: vi.fn(), push: vi.fn() }), usePathname: () => "/clientes" }));

type Contact = components["schemas"]["ContactDto"];
type Origin = components["schemas"]["ContactOriginDto"];
type Review = components["schemas"]["OwnershipReviewDto"];

const broker = ["customer:read", "customer:write", "customer:document"];
const manager = [...broker, "customer:manage"];
const agency: Origin = { ownership: "agency", owner_id: null, assignee_id: "caio", changed_by_others: [] };
const changed = (block: Origin["changed_by_others"][number]["block"]) => ({ block, changed_at: "2026-12-20T15:00:00Z" });
let contact: Contact;
let sent: unknown[];

const openRecord = (permissions = manager, kind: "agency" | "individual" = "agency") =>
  (openRowsWhenShown(), renderSignedIn(
    <>
      <ContactPage id={bia.id} PrivacyActions={PrivacyActions} />
      <Toaster />
    </>,
    permissions,
    kind,
  ));
const section = (name: string) => screen.findByRole("region", { name });
const press = async (name: string | RegExp) => userEvent.click(await screen.findByRole("button", { name }));

afterEach(() => {
  toast.dismiss();
});

beforeEach(() => {
  Element.prototype.scrollIntoView = vi.fn();
  vi.stubGlobal("requestAnimationFrame", (callback: () => void) => setTimeout(callback));
  contact = { ...bia, origin: agency };
  sent = [];
  serveRecord(() => contact);
  serveMembers([
    { ...member("ana", "Ana Exemplo", true), role: "owner" },
    member("caio", "Caio Teste"),
    member("davi", "Davi Teste"),
    { ...member("eva", "Eva Teste"), role: "admin" },
  ]);
  server.use(
    http.put("*/api/contacts/:id/assignee", async ({ request }) => {
      const body = (await request.json()) as { version: number; assignee_id: string | null };
      sent.push(body);
      contact = { ...contact, version: 4, origin: { ...agency, ...contact.origin, assignee_id: body.assignee_id } };
      return HttpResponse.json({ data: { id: bia.id, version: 4 } });
    }),
    http.post("*/api/contacts/:id/restore-data", async ({ request }) => {
      sent.push(await request.json());
      contact = { ...contact, version: 4, profession: "Engenheira", origin: { ...agency, ...contact.origin, changed_by_others: [] } };
      return HttpResponse.json({ data: { id: bia.id, version: 4 } });
    }),
  );
});

it("adds nothing to the record of an individual account, not even a request", async () => {
  contact = bia;
  const members = vi.fn();
  server.use(http.get("*/api/members", () => void members()));
  openRecord(manager, "individual");
  await section("Contato");
  expect(screen.queryByRole("region", { name: "Atendimento" })).not.toBeInTheDocument();
  expect(screen.queryByRole("option", { name: "Atendimento" })).not.toBeInTheDocument();
  expect(screen.queryByRole("heading", { name: "Cadastro repetido" })).not.toBeInTheDocument();
  expect(screen.queryByRole("button", { name: /Voltar ao meu valor/ })).not.toBeInTheDocument();
  expect(await screen.findByText("Nenhuma próxima ação.")).toBeInTheDocument();
  expect(members).not.toHaveBeenCalled();
});

it("shows the CPF of a colleague's customer without editing, and the RG as before", async () => {
  contact = { ...contact, origin: { ...agency, ownership: "broker", owner_id: "caio" } };
  openRecord(broker);
  const documents = within(await section("Documentos pessoais"));
  expect(
    await documents.findByText("Só quem trouxe o cliente, o titular ou um administrador preenche o CPF ou CNPJ."),
  ).toBeInTheDocument();
  expect(documents.queryByRole("button", { name: "Alterar CPF" })).not.toBeInTheDocument();
  await press("Alterar RG");
  const sheet = within(await screen.findByRole("dialog"));
  expect(sheet.queryByRole("button", { name: "Alterar CPF" })).not.toBeInTheDocument();
  expect(sheet.getByLabelText("RG")).toBeInTheDocument();
});

describe("person in charge", () => {
  const openSheet = async () => {
    await press("Trocar responsável");
    const sheet = within(await screen.findByRole("dialog", { name: "Trocar responsável" }));
    await sheet.findByRole("radio", { name: "Caio Teste" });
    return sheet;
  };

  it("shows who brought and who attends, and only owner and admin change it", async () => {
    contact = { ...contact, origin: { ...agency, ownership: "broker", owner_id: "ana" } };
    openRecord(broker);
    const attendance = within(await section("Atendimento"));
    expect(await attendance.findByText("Ana Exemplo (você)")).toBeInTheDocument();
    expect(attendance.getByText("Caio Teste")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Trocar responsável" })).not.toBeInTheDocument();
  });

  it("says the consequences, saves with the version and returns the focus", async () => {
    openRecord();
    const sheet = await openSheet();
    const consequences = sheet.getByRole("status");
    expect(consequences).toBeEmptyDOMElement();
    await userEvent.click(sheet.getByRole("radio", { name: "Davi Teste" }));
    expect(consequences).toHaveTextContent("Quem trouxe o cliente não muda.");
    expect(consequences).toHaveTextContent("Caio Teste deixa de ver este cliente. Continua vendo os negócios");
    expect(consequences).toHaveTextContent("Davi Teste passa a ver o cadastro.");
    await userEvent.click(sheet.getByRole("radio", { name: "Eva Teste" }));
    expect(consequences).not.toHaveTextContent("passa a ver o cadastro");
    await userEvent.click(sheet.getByRole("radio", { name: "Sem responsável" }));
    await userEvent.click(sheet.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("Responsável alterado.")).toBeInTheDocument();
    expect(sent).toEqual([{ version: 3, assignee_id: null }]);
    const button = await screen.findByRole("button", { name: "Escolher responsável" });
    await waitFor(() => expect(button).toHaveFocus());
  });

  it("does not say that who brought the customer loses it", async () => {
    contact = { ...contact, origin: { ...agency, ownership: "broker", owner_id: "caio" } };
    openRecord();
    const sheet = await openSheet();
    await userEvent.click(sheet.getByRole("radio", { name: "Davi Teste" }));
    expect(sheet.getByRole("status")).not.toHaveTextContent("deixa de ver");
  });

  it("sends nothing without a change", async () => {
    openRecord();
    const sheet = await openSheet();
    await userEvent.click(sheet.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(sent).toEqual([]);
  });

  it("goes from a refusal to the repeated customer, without asking to discard", async () => {
    const message = "Esta pessoa já atende outro cadastro com este documento. Una os dois cadastros antes de trocar o responsável.";
    server.use(
      http.put("*/api/contacts/:id/assignee", () => {
        contact = { ...contact, origin: { ...agency, repeated: [{ id: "outro", name: "Beatriz Inventada", assignee_id: "davi" }] } };
        return refuse(409, message, null, "refused");
      }),
    );
    openRecord();
    const sheet = await openSheet();
    await userEvent.click(sheet.getByRole("radio", { name: "Davi Teste" }));
    await userEvent.click(sheet.getByRole("button", { name: "Salvar" }));
    expect(await sheet.findByText(message)).toBeInTheDocument();
    await userEvent.click(sheet.getByRole("button", { name: "Ver cadastro repetido" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(screen.queryByText("Descartar o que você digitou?")).not.toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("heading", { name: "Cadastro repetido" })).toHaveFocus());
    expect(screen.getByText("Responsável: Davi Teste")).toBeInTheDocument();
  });

  it("reloads after someone else's change", async () => {
    server.use(http.put("*/api/contacts/:id/assignee", () => refuse(409, "x", null, "conflict"), { once: true }));
    openRecord();
    const sheet = await openSheet();
    await userEvent.click(sheet.getByRole("radio", { name: "Davi Teste" }));
    await userEvent.click(sheet.getByRole("button", { name: "Salvar" }));
    contact = { ...contact, version: 9 };
    await userEvent.click(await sheet.findByRole("button", { name: "Recarregar" }));
    await waitFor(() => expect(sheet.getByRole("radio", { name: "Caio Teste" })).toBeChecked());
    await userEvent.click(sheet.getByRole("radio", { name: "Davi Teste" }));
    await userEvent.click(sheet.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(sent).toEqual([{ version: 9, assignee_id: "davi" }]));
  });

  it("does not close a sheet opened while the repeated customer was being read", async () => {
    server.use(http.put("*/api/contacts/:id/assignee", () => refuse(409, "Já atende outro.", null, "refused")));
    openRecord();
    const first = await openSheet();
    await userEvent.click(first.getByRole("radio", { name: "Davi Teste" }));
    await userEvent.click(first.getByRole("button", { name: "Salvar" }));
    const { held, release } = heldRequest();
    let answered = false;
    server.use(
      http.get("*/api/contacts/:id", async () => {
        await held;
        answered = true;
        return HttpResponse.json({ data: contact });
      }),
    );
    const button = await first.findByRole("button", { name: "Ver cadastro repetido" });
    await userEvent.click(button);
    expect(button).toHaveAttribute("aria-disabled", "true");
    await userEvent.click(first.getByRole("button", { name: "Cancelar" }));
    await press("Descartar");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    const second = await openSheet();
    await userEvent.click(second.getByRole("radio", { name: "Eva Teste" }));
    release();
    await waitFor(() => expect(answered).toBe(true));
    await new Promise((resolve) => setTimeout(resolve, 100));
    expect(second.getByRole("radio", { name: "Eva Teste" })).toBeChecked();
  });

  it("offers to try again when the names fail", async () => {
    contact = { ...contact, origin: { ...agency, repeated: [{ id: "outro", name: "Beatriz Inventada", owner_id: "davi" }] } };
    server.use(http.get("*/api/members", () => refuse(500), { once: true }));
    openRecord();
    const attendance = within(await section("Atendimento"));
    expect(await attendance.findByText("Não foi possível carregar os nomes.")).toBeInTheDocument();
    expect(screen.getAllByText("Não foi possível carregar os nomes.")).toHaveLength(1);
    await userEvent.click(attendance.getByRole("button", { name: "Tentar novamente" }));
    expect(await attendance.findByText("Caio Teste")).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Atendimento" })).toHaveFocus();
  });
});

describe("a value that someone else changed", () => {
  beforeEach(() => {
    contact = {
      ...contact,
      origin: { ...agency, ownership: "broker", owner_id: "ana", changed_by_others: [changed("profession"), changed("document")] },
    };
  });
  const restore = async () => {
    await press("Voltar ao meu valor: a profissão");
    const dialog = await screen.findByRole("alertdialog", { name: "Voltar ao seu valor?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Voltar ao meu valor" }));
  };

  it("goes back after asking, with the focus on the section", async () => {
    openRecord(broker);
    const about = await section("Sobre a pessoa");
    expect(about).toHaveTextContent(
      "Outra pessoa alterou a profissão em 20/12/2026. Até 19/01/2027, você pode voltar ao valor que tinha preenchido.",
    );
    expect(await section("Documentos pessoais")).toHaveTextContent("Outra pessoa alterou o CPF");
    await restore();
    expect(await screen.findByText("Seu valor voltou.")).toBeInTheDocument();
    expect(sent).toEqual([{ version: 3, block: "profession" }]);
    expect(within(about).getByText("Engenheira")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("heading", { name: "Sobre a pessoa" })).toHaveFocus());
  });

  it.each([
    ["person" as const, "o nome"],
    ["company" as const, "o nome da empresa"],
  ])("covers the name, the WhatsApp and the e-mail of a %s", async (contact_type, name) => {
    const changes = [changed("name"), changed("whatsapp"), changed("email")];
    contact = { ...contact, contact_type, origin: { ...agency, owner_id: "ana", changed_by_others: changes } };
    openRecord(broker);
    const data = await section("Contato");
    for (const item of [name, "o WhatsApp", "o e-mail"]) {
      expect(data).toHaveTextContent(`Outra pessoa alterou ${item} em 20/12/2026.`);
      expect(within(data).getByRole("button", { name: `Voltar ao meu valor: ${item}` })).toBeInTheDocument();
    }
    await press("Voltar ao meu valor: o WhatsApp");
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Voltar ao meu valor" }));
    await waitFor(() => expect(sent).toEqual([{ version: 3, block: "whatsapp" }]));
  });

  it("hides again a CPF that was open", async () => {
    server.use(http.post("*/api/contacts/:id/reveals", () => HttpResponse.json({ data: { value: "52998224725" } })));
    openRecord(broker);
    const documents = within(await section("Documentos pessoais"));
    await press("Mostrar CPF");
    expect(await documents.findByText("529.982.247-25")).toBeInTheDocument();
    await press("Voltar ao meu valor: o CPF");
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Voltar ao meu valor" }));
    expect(await screen.findByText("Seu valor voltou.")).toBeInTheDocument();
    await waitFor(() => expect(documents.queryByText("529.982.247-25")).not.toBeInTheDocument());
  });

  it("says nothing about a document to who cannot see documents", async () => {
    openRecord(["customer:read", "customer:write"]);
    await section("Sobre a pessoa");
    expect(screen.queryByText(/alterou o CPF/)).not.toBeInTheDocument();
  });

  it.each([
    ["refused", "Não há mais um valor seu guardado para este dado. Ele fica disponível por 30 dias.", 0],
    ["conflict", "O cadastro mudou. Confira e tente de novo.", 1],
  ])("explains a %s and reads the customer again", async (code, text, left) => {
    server.use(
      http.post("*/api/contacts/:id/restore-data", () => {
        const kept = code === "conflict" ? [changed("profession")] : [];
        contact = { ...contact, version: 5, origin: { ...agency, owner_id: "ana", changed_by_others: kept } };
        return refuse(409, "Não há um valor seu para voltar neste dado.", null, code);
      }),
    );
    openRecord(broker);
    await restore();
    const alert = await screen.findByText(text);
    await waitFor(() => expect(alert.closest("[tabindex='-1']")).toHaveFocus());
    expect(screen.queryAllByRole("button", { name: /^Voltar ao meu valor: a profissão/ })).toHaveLength(left);
  });
});

describe("a value that goes back without an answer", () => {
  it.each([
    ["went back", 4, [], "Seu valor voltou."],
    [
      "may have gone back, when it is still kept",
      3,
      [changed("profession")],
      "Não deu para confirmar se o seu valor voltou. Verifique sua conexão e confira este dado antes de repetir.",
    ],
    [
      "may have gone back, when it only left the list with its term",
      3,
      [],
      "Não deu para confirmar se o seu valor voltou. Verifique sua conexão e confira este dado antes de repetir.",
    ],
  ])("says that it %s", async (_, version, kept, text) => {
    contact = { ...contact, origin: { ...agency, owner_id: "ana", changed_by_others: [changed("profession")] } };
    server.use(
      http.post("*/api/contacts/:id/restore-data", () => {
        contact = { ...contact, version, origin: { ...agency, owner_id: "ana", changed_by_others: kept } };
        return HttpResponse.error();
      }),
    );
    openRecord(broker);
    await press("Voltar ao meu valor: a profissão");
    const dialog = within(await screen.findByRole("alertdialog"));
    await userEvent.click(dialog.getByRole("button", { name: "Voltar ao meu valor" }));
    expect(await screen.findByText(text)).toBeInTheDocument();
  });
});

describe("a repeated customer", () => {
  it("offers the merge only with the same origin, and returns the focus to its button", async () => {
    contact = {
      ...contact,
      origin: {
        ...agency,
        repeated: [
          { id: "beatriz", name: "Beatriz Inventada", owner_id: null, assignee_id: null },
          { id: "bianca", name: "Bianca Inventada", owner_id: "davi", assignee_id: "davi" },
        ],
      },
    };
    openRecord();
    const heading = await screen.findByRole("heading", { name: "Cadastro repetido" });
    expect(heading).not.toHaveFocus();
    expect(screen.getByText("Este CPF também está em:")).toBeInTheDocument();
    expect(await screen.findByText("Quem trouxe: Davi Teste")).toBeInTheDocument();
    expect(screen.getByText(/origens diferentes não podem ser unidos/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Unir cadastros com Bianca Inventada" })).not.toBeInTheDocument();
    const merge = screen.getByRole("button", { name: "Unir cadastros com Beatriz Inventada" });
    await userEvent.click(merge);
    expect(await screen.findByRole("dialog", { name: "Unir cadastros" })).toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(merge).toHaveFocus());
  });
});

describe("a broker who brought the customer", () => {
  it("may merge, but not export nor anonymize", async () => {
    contact = { ...contact, origin: { ...agency, ownership: "broker", owner_id: "ana" } };
    openRecord(broker);
    expect(await screen.findByRole("button", { name: "Unir com outro cadastro" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Exportar dados" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Anonimizar" })).not.toBeInTheDocument();
    await press("Unir com outro cadastro");
    expect(await screen.findByText("Só dá para unir clientes que você trouxe.")).toBeInTheDocument();
  });

  it.each([
    ["only attends", { ...agency, assignee_id: "ana" }, broker],
    ["attends who another broker brought", { ...agency, ownership: "broker" as const, owner_id: "davi", assignee_id: "ana" }, broker],
    ["cannot see documents", { ...agency, owner_id: "ana" }, ["customer:read", "customer:write"]],
  ])("has no merge when the reader %s", async (_, origin, permissions) => {
    contact = { ...contact, origin };
    openRecord(permissions);
    expect(await within(await section("Atendimento")).findByText("Ana Exemplo (você)")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Unir com outro cadastro" })).not.toBeInTheDocument();
  });
});

describe("what who brought the customer keeps", () => {
  const message = "Só quem trouxe o cliente pode apagar este dado.";

  it("says why a protected value cannot be emptied", async () => {
    server.use(http.patch("*/api/contacts/:id", () => refuse(409, message, null, "refused")));
    openRecord();
    await section("Sobre a pessoa");
    await press("Editar Sobre a pessoa");
    const sheet = within(await screen.findByRole("dialog"));
    await userEvent.clear(sheet.getByLabelText(/^Profissão/));
    await userEvent.click(sheet.getByRole("button", { name: "Salvar" }));
    expect(await sheet.findByText(message)).toBeInTheDocument();
    expect(sheet.queryByRole("button", { name: "Recarregar" })).not.toBeInTheDocument();
  });

  it("says why a file cannot be removed", async () => {
    const file = {
      id: "contrato",
      kind: "contract",
      file_name: "contrato.pdf",
      content_type: "application/pdf",
      size_bytes: 1024,
      created_at: "2026-12-01T15:00:00Z",
      contact_id: bia.id,
      deal_id: null,
    };
    server.use(
      http.get("*/api/contact-documents", () => HttpResponse.json({ data: [file] })),
      http.delete("*/api/contact-documents/:id", () => refuse(409, message, null, "refused")),
    );
    openRecord();
    await press("Remover contrato.pdf");
    await userEvent.click(await screen.findByRole("button", { name: "Remover" }));
    expect(await screen.findByText(message)).toBeInTheDocument();
    expect(screen.getByText("contrato.pdf", { selector: "p" })).toBeInTheDocument();
  });
});

describe("reviewing who brought", () => {
  const review = (id: string, is_repeated = false): Review => ({
    contact_id: id,
    name: `Cliente ${id}`,
    owner_id: "davi",
    registered_at: "2026-12-20T15:00:00Z",
    is_repeated,
    older_contact_id: is_repeated ? "antigo" : null,
  });
  let rows: Review[];
  let asked: string[];

  beforeEach(() => {
    rows = [review("um", true), review("dois")];
    asked = [];
    server.use(
      http.get("*/api/contacts/ownership-reviews", ({ request }) => {
        const page = Number(new URL(request.url).searchParams.get("page"));
        asked.push(String(page));
        return list(rows.slice((page - 1) * 20, page * 20), rows.length, page);
      }),
      http.get("*/api/contacts", () => list([summary("bia", "Bia Inventada")])),
      http.post("*/api/contacts/:id/ownership-review", async ({ request, params }) => {
        sent.push([params.id, await request.json()]);
        rows = rows.filter(({ contact_id }) => contact_id !== params.id);
        return new HttpResponse(null, { status: 204 });
      }),
    );
  });

  const openReviews = (permissions = manager, kind: "agency" | "individual" = "agency", search = "") =>
    renderSignedIn(
      <NuqsTestingAdapter hasMemory searchParams={search}>
        <ReviewsPage />
        <Toaster />
      </NuqsTestingAdapter>,
      permissions,
      kind,
    );

  it("says under the list that the names failed", async () => {
    server.use(http.get("*/api/members", () => refuse(500)));
    openReviews();
    const failure = await screen.findByText("Não foi possível carregar os nomes.");
    expect((await screen.findByText("Cliente dois")).compareDocumentPosition(failure)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
  });

  it("marks each one with what was shown, and moves the focus on", async () => {
    openReviews();
    expect(await screen.findByText("Parece repetido")).toBeInTheDocument();
    expect((await screen.findAllByText(/Davi Teste/)).length).toBe(2);
    expect(screen.getByRole("link", { name: "Ver o cadastro anterior, parecido com Cliente um" })).toHaveAttribute(
      "href",
      "/clientes/antigo",
    );
    await press("Marcar como revisado: Cliente um");
    expect(await screen.findByText("Marcado como revisado.")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByText("Cliente um")).not.toBeInTheDocument());
    expect(screen.getByText("Cliente dois").closest("li, tr")).toHaveFocus();
    await press("Marcar como revisado: Cliente dois");
    expect(await screen.findByText("Nada para revisar")).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 1 })).toHaveFocus();
    expect(sent).toEqual([
      ["um", { is_repeated: true }],
      ["dois", { is_repeated: false }],
    ]);
  });

  it("goes to the last page that exists after its last row", async () => {
    rows = Array.from({ length: 21 }, (_, index) => review(String(index + 1)));
    openReviews(manager, "agency", "?pagina=2");
    await press("Marcar como revisado: Cliente 21");
    expect(await screen.findByText("Cliente 1")).toBeInTheDocument();
  });

  it("reads the list again when the answer was lost", async () => {
    server.use(
      http.post("*/api/contacts/:id/ownership-review", () => {
        rows = rows.slice(1);
        return HttpResponse.error();
      }),
    );
    openReviews();
    await press("Marcar como revisado: Cliente um");
    expect(await screen.findByText(/^Não deu para confirmar se o cliente Cliente um foi marcado como revisado/)).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByText("Cliente um")).not.toBeInTheDocument());
    act(() => dropNoticesWithData());
    await waitFor(() => expect(screen.queryByText(/^Não deu para confirmar/)).not.toBeInTheDocument());
  });

  it("says when it is no longer in the list, and keeps the row when refused", async () => {
    server.use(http.post("*/api/contacts/:id/ownership-review", () => refuse(500), { once: true }));
    openReviews();
    await press("Marcar como revisado: Cliente um");
    expect(await screen.findByText(/^Não deu para confirmar se o cliente Cliente um foi marcado como revisado\. Veja a lista/)).toBeInTheDocument();
    expect(screen.getByText("Cliente um")).toBeInTheDocument();
    server.use(
      http.post("*/api/contacts/:id/ownership-review", () => {
        rows = rows.slice(1);
        return refuse(404);
      }),
    );
    await press("Marcar como revisado: Cliente um");
    expect(await screen.findByText("Este cliente não está mais na lista.")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByText("Cliente um")).not.toBeInTheDocument());
  });

  it.each([
    ["a broker", broker, "agency" as const],
    ["an individual account", manager, "individual" as const],
  ])("is closed to %s, without asking the API", async (_, permissions, kind) => {
    openReviews(permissions, kind);
    expect(await screen.findByText("Acesso não permitido")).toBeInTheDocument();
    expect(asked).toEqual([]);
  });

  it("is offered in Clientes only to who can review and while there is something", async () => {
    const openContacts = (permissions = manager, kind: "agency" | "individual" = "agency") =>
      renderSignedIn(
        <NuqsTestingAdapter>
          <ContactsPage />
        </NuqsTestingAdapter>,
        permissions,
        kind,
      );
    const first = openContacts();
    expect(await screen.findByRole("link", { name: "Revisar quem trouxe (2)" })).toHaveAttribute("href", "/clientes/revisar");
    first.unmount();
    asked = [];
    const second = openContacts(manager, "individual");
    await screen.findByRole("table");
    expect(screen.queryByRole("link", { name: /Revisar quem trouxe/ })).not.toBeInTheDocument();
    second.unmount();
    openContacts(broker);
    await screen.findByRole("table");
    expect(screen.queryByRole("link", { name: /Revisar quem trouxe/ })).not.toBeInTheDocument();
    expect(asked).toEqual([]);
  });
});

it("says on each closed row that another person changed it, in place of the usual words", async () => {
  contact = {
    ...bia,
    origin: { ...agency, changed_by_others: [changed("whatsapp"), changed("document"), changed("profession"), changed("address")] },
  };
  renderSignedIn(<ContactPage id={bia.id} />, broker, "agency");

  for (const name of ["Contato", "Documentos pessoais", "Sobre a pessoa", "Endereço"]) {
    expect(await screen.findByRole("button", { name: `${name} Mudado por outra pessoa`, expanded: false })).toBeVisible();
  }
});
