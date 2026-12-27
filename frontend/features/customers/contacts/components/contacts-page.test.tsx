import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { NuqsTestingAdapter, type OnUrlUpdateFunction } from "nuqs/adapters/testing";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { renderSignedIn } from "@/features/customers/shared/components/test-support";
import { expectFailureAfterDiscarding, heldRequest } from "@/test/late-failure";
import { holdLeavingSheets } from "@/test/leaving-sheet";
import { server } from "@/test/server";
import { ContactsPage } from "./contacts-page";
import { bia, launch, list, refuse, summary, vip } from "./test-support";

const { push } = vi.hoisted(() => ({ push: vi.fn() }));
vi.mock("next/navigation", () => ({ useRouter: () => ({ push }) }));

const assistant = ["customer:read", "customer:write"];
const broker = [...assistant, "customer:document"];
let asked: URLSearchParams[];
let searches: unknown[];

function open(
  searchParams = "",
  permissions = broker,
  onUrlUpdate?: OnUrlUpdateFunction,
  kind?: "individual" | "agency",
) {
  return renderSignedIn(
    <NuqsTestingAdapter searchParams={searchParams} onUrlUpdate={onUrlUpdate} hasMemory>
      <ContactsPage />
      <Toaster />
    </NuqsTestingAdapter>,
    permissions,
    kind,
  );
}

const search = () => screen.getByRole("searchbox");
const sheet = () => screen.findByRole("dialog", { name: "Novo cliente" });

afterEach(() => {
  toast.dismiss();
});

beforeEach(() => {
  push.mockReset();
  asked = [];
  searches = [];
  server.use(
    http.get("*/api/labels", () => HttpResponse.json({ data: [launch, vip] })),
    http.get("*/api/contacts", ({ request }) => {
      asked.push(new URL(request.url).searchParams);
      return list([summary("bia", "Bia Inventada")]);
    }),
    http.post("*/api/contacts/searches", async ({ request }) => {
      searches.push(await request.json());
      return list([summary("caio", "Caio Exemplo")]);
    }),
  );
});

describe("list", () => {
  it("leads to the removed ones, also when the list is empty, only who can erase them", async () => {
    server.use(http.get("*/api/contacts", () => list([])));
    const { unmount } = open("", broker);
    await screen.findByRole("heading", { level: 2 });
    expect(screen.queryByRole("link", { name: "Clientes removidos" })).not.toBeInTheDocument();
    unmount();
    open("", [...broker, "customer:manage"]);
    await screen.findByRole("heading", { level: 2 });
    expect(screen.getByRole("link", { name: "Clientes removidos" })).toHaveAttribute("href", "/clientes/removidos");
  });

  it("shows each customer with one link and reads the filters of the address", async () => {
    open("?busca=bia&perfil=comprador&origem=lista-da-imobiliaria&pagina=2");
    const table = await screen.findByRole("table");
    expect(within(table).getByRole("link", { name: "Bia Inventada" })).toHaveAttribute("href", "/clientes/bia");
    const number = within(table).getByRole("link", { name: "(62) 99999-0000, escrever no WhatsApp: Bia Inventada (abre em nova aba)" });
    expect(number).toHaveTextContent(/^\(62\) 99999-0000$/);
    expect(number).toHaveAttribute("href", "https://wa.me/5562999990000");
    expect(within(table).getByText("01/12/2026")).toBeInTheDocument();
    // On the phone, the card opens the record and the number is another link, never inside it.
    const card = screen.getAllByRole("link", { name: "Bia Inventada" }).find((link) => !table.contains(link))!.closest("li")!;
    const [record, write] = within(card).getAllByRole("link");
    expect(record).toHaveAttribute("href", "/clientes/bia");
    expect(record).not.toContainElement(write!);
    expect(write).toHaveAccessibleName("(62) 99999-0000, escrever no WhatsApp: Bia Inventada (abre em nova aba)");
    expect(write).toHaveAttribute("href", "https://wa.me/5562999990000");
    expect(Object.fromEntries(asked[0])).toEqual({
      text: "bia",
      profile: "buyer",
      source: "agency_list",
      page: "2",
      per_page: "20",
    });
    expect(screen.getByRole("button", { name: "Filtros (2)" })).toBeInTheDocument();
  });

  it("shows three labels in the card, and says how many are left", async () => {
    const labels = [1, 2, 3, 4, 5].map((n) => ({ ...launch, id: `${n}`, name: `Etiqueta ${n}` }));
    server.use(http.get("*/api/contacts", () => list([{ ...summary("bia", "Bia Inventada"), labels }])));
    open();
    const table = within(await screen.findByRole("table"));
    expect(table.getAllByText(/^Etiqueta \d$/)).toHaveLength(5);
    const card = within(screen.getAllByRole("listitem").find((item) => within(item).queryByText("Bia Inventada"))!);
    expect(card.getAllByText(/^Etiqueta \d$/)).toHaveLength(3);
    expect(card.getByText("e mais 2 etiquetas")).toBeInTheDocument();
  });

  it("filters by label, and ignores one that is gone", async () => {
    const { unmount } = open(`?etiqueta=${vip.id}`);
    await screen.findByRole("table");
    expect(asked.at(-1)?.get("label_id")).toBe(vip.id);
    unmount();
    open("?etiqueta=0193e0a0-0000-7000-8000-0000000000ff");
    await screen.findByRole("table");
    await waitFor(() => expect(asked.at(-1)?.has("label_id")).toBe(false));
    await userEvent.selectOptions(screen.getByRole("combobox", { name: "Etiqueta" }), "Lançamento");
    await waitFor(() => expect(asked.at(-1)?.get("label_id")).toBe(launch.id));
  });

  it("searches after typing stops, returns to page 1 and says the result", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    open("?pagina=3", broker, onUrlUpdate);
    await screen.findByRole("table");
    await userEvent.type(search(), "Bia ");
    expect(await screen.findByText("1 cliente encontrado.")).toHaveAttribute("role", "status");
    expect(onUrlUpdate).toHaveBeenLastCalledWith(expect.objectContaining({ queryString: "?busca=Bia" }));
    expect(search()).toHaveValue("Bia ");
    expect(asked.map((query) => query.get("text"))).toEqual([null, "Bia"]);
  });

  it("sends a CPF in the body and never to the address", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    open("?busca=ana", broker, onUrlUpdate);
    await screen.findByRole("table");
    await userEvent.clear(search());
    await userEvent.type(search(), "529.982.247-25");
    await waitFor(() => expect(screen.getAllByText("Caio Exemplo")).toHaveLength(2));
    expect(searches).toEqual([{ document: "529.982.247-25", page: 1, per_page: 20 }]);
    expect(onUrlUpdate.mock.calls.every(([{ queryString }]) => !/\d/.test(queryString))).toBe(true);
    expect(asked.every((query) => !query.get("text")?.includes("247"))).toBe(true);
    expect(search()).toHaveValue("529.982.247-25");
  });

  it("keeps every prefix of a CPF typed slowly out of the address and the query", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    open("", broker, onUrlUpdate);
    await screen.findByRole("table");
    const user = userEvent.setup({ delay: 400 });
    await user.type(search(), "529.982.247-25");
    await waitFor(() => expect(searches).toEqual([{ document: "529.982.247-25", page: 1, per_page: 20 }]));
    expect(onUrlUpdate.mock.calls.map(([{ queryString }]) => queryString).filter((q) => /\d/.test(q))).toEqual([]);
    expect(asked.map((query) => query.get("text")).filter((text) => /\d/.test(text ?? ""))).toEqual([]);
  }, 15_000);

  it("keeps a CPF typed slowly after a name out of the address and the query", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    open("", broker, onUrlUpdate);
    await screen.findByRole("table");
    await userEvent.setup({ delay: 400 }).type(search(), "Bia 529.982.247-25");
    expect(await screen.findByText(/Digite o CPF ou CNPJ completo, sem outras palavras/)).toBeInTheDocument();
    const sent = [
      ...onUrlUpdate.mock.calls.map(([{ queryString }]) => queryString),
      ...asked.map((query) => query.get("text") ?? ""),
    ];
    expect(sent.filter((text) => /529\.\d|\d{4}/.test(text))).toEqual([]);
    expect(searches).toEqual([]);
  }, 15_000);

  it.each(["529.982.247", "529.982.247-26", "Bia 529.982.247-25"])("asks nothing about %s", async (text) => {
    open();
    await screen.findByRole("table");
    await userEvent.type(search(), text);
    expect(await screen.findByText(/Digite o CPF ou CNPJ completo, sem outras palavras/)).toBeInTheDocument();
    expect(searches).toEqual([]);
    expect(asked.map((query) => query.get("text")).filter((asking) => /\d{3}\.\d/.test(asking ?? ""))).toEqual([]);
  });

  it("does not ask about a CPF without the permission", async () => {
    open("", assistant);
    await screen.findByRole("table");
    expect(screen.getByRole("searchbox", { name: "Buscar por nome, WhatsApp ou e-mail" })).toBeInTheDocument();
    await userEvent.type(search(), "529.982.247-25");
    expect(await screen.findByText(/Você não pode buscar por CPF ou CNPJ/)).toBeInTheDocument();
    expect(searches).toEqual([]);
  });

  it("asks for a number that is both a mobile and a CPF without choosing for the person", async () => {
    open("", assistant);
    await screen.findByRole("table");
    await userEvent.type(search(), "62999989970");
    await waitFor(() => expect(searches).toEqual([{ document_or_whatsapp: "62999989970", page: 1, per_page: 20 }]));
  });

  it("waits for the answer before saying that nothing was found", async () => {
    server.use(http.get("*/api/contacts", () => list([])));
    open("?perfil=vendedor");
    await screen.findByText("Nada encontrado com estes filtros");
    let release = () => {};
    const held = new Promise<void>((resolve) => (release = resolve));
    server.use(
      http.get("*/api/contacts", async () => {
        await held;
        return list([]);
      }),
    );
    await userEvent.click(screen.getByRole("button", { name: "Limpar filtros" }));
    await waitFor(() => expect(screen.queryByText("Nada encontrado com estes filtros")).not.toBeInTheDocument());
    expect(await screen.findByText("Carregando…")).toBeInTheDocument();
    release();
    expect(await screen.findByText("Nenhum cliente ainda")).toBeInTheDocument();
  });

  it("tells an empty account from filters that hide everything, and clears them", async () => {
    server.use(http.get("*/api/contacts", () => list([])));
    open("?perfil=vendedor");
    expect(await screen.findByText("Nada encontrado com estes filtros")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Limpar filtros" }));
    expect(await screen.findByText("Nenhum cliente ainda")).toBeInTheDocument();
    expect(search()).toHaveFocus();
  });

  it("offers to try again when it fails", async () => {
    server.use(http.get("*/api/contacts", () => refuse(404), { once: true }));
    open();
    expect(await screen.findByText("Não foi possível carregar seus clientes.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Tentar novamente" }));
    expect(await screen.findByRole("table")).toBeInTheDocument();
  });
});

describe("new customer", () => {
  const created: unknown[] = [];
  const fill = async (name = "Bia Inventada") => {
    await userEvent.type(within(await sheet()).getByLabelText("Nome"), name);
    await userEvent.type(screen.getByLabelText("WhatsApp"), "62999990000");
  };
  const save = () => userEvent.click(screen.getByRole("button", { name: "Salvar" }));

  beforeEach(() => {
    created.length = 0;
    server.use(
      http.post("*/api/contacts/matches", () => HttpResponse.json({ data: [] })),
      http.post("*/api/contacts", async ({ request }) => {
        created.push(await request.json());
        return HttpResponse.json({ data: bia }, { status: 201 });
      }),
    );
  });

  it("needs only a name and a WhatsApp, and goes to the record", async () => {
    open("?novo=1");
    await sheet();
    await save();
    expect(await screen.findByText("Informe o nome.")).toBeInTheDocument();
    expect(screen.getByText("Informe um WhatsApp válido.")).toBeInTheDocument();
    await fill();
    await save();
    await waitFor(() => expect(push).toHaveBeenCalledWith(`/clientes/${bia.id}`));
    expect(created).toEqual([
      {
        contact_type: "person",
        name: "Bia Inventada",
        whatsapp: "+5562999990000",
        email: null,
        profiles: [],
        source: null,
        notes: null,
      },
    ]);
    expect(await screen.findByText("Cliente cadastrado.")).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it.each([
    ["a broker", broker, "A imobiliária entregou"],
    ["who manages", [...broker, "customer:manage"], "A imobiliária"],
  ])("in an agency, asks %s who brought the customer", async (_, permissions, delivered) => {
    open("?novo=1", permissions, undefined, "agency");
    await fill();
    const choices = within(screen.getByRole("radiogroup", { name: "Quem trouxe este cliente?" }));
    expect(choices.getAllByRole("radio").map((radio) => radio.getAttribute("aria-checked"))).toEqual(["false", "false"]);
    await save();
    expect(await screen.findByText("Diga quem trouxe este cliente.")).toBeInTheDocument();
    expect(choices.getByRole("radio", { name: "Eu trouxe" })).toHaveFocus();
    expect(created).toEqual([]);
    await userEvent.click(choices.getByRole("radio", { name: delivered }));
    await save();
    await waitFor(() => expect(created).toEqual([expect.objectContaining({ ownership: "agency" })]));
  });

  it("asks nothing about who brought the customer in an individual account", async () => {
    open("?novo=1");
    await sheet();
    expect(screen.queryByRole("radiogroup", { name: "Quem trouxe este cliente?" })).not.toBeInTheDocument();
    const message = "Esta conta não separa quem trouxe o cliente.";
    server.use(http.post("*/api/contacts", () => refuse(422, message, "ownership")));
    await fill();
    await save();
    expect(await screen.findByRole("alert")).toHaveTextContent(message);
  });

  it("opens the closed fields when the problem is in one of them", async () => {
    open("?novo=1");
    await fill();
    const more = screen.getByRole("button", { name: "Mais dados" });
    await userEvent.click(more);
    await userEvent.type(screen.getByLabelText("E-mail (opcional)"), "bia@");
    await userEvent.click(more);
    expect(more).toHaveAttribute("aria-expanded", "false");
    await save();
    expect(await screen.findByText("Informe um e-mail válido, como nome@exemplo.com.")).toBeVisible();
    expect(screen.getByLabelText("E-mail (opcional)")).toHaveFocus();
    expect(created).toEqual([]);
  });

  it("shows who is already registered, and creates nothing when that record is used", async () => {
    const match = { id: "caio", name: "Caio Exemplo", whatsapp: "+5562999990000", reasons: ["whatsapp"] };
    server.use(http.post("*/api/contacts/matches", () => HttpResponse.json({ data: [match] })));
    open("?novo=1");
    await fill();
    await save();
    expect(await screen.findByRole("heading", { name: "Esta pessoa já está cadastrada?" })).toHaveFocus();
    await userEvent.type(screen.getByLabelText("Nome"), "!");
    expect(screen.queryByText("Mesmo WhatsApp")).not.toBeInTheDocument();
    await save();
    await userEvent.click(await screen.findByRole("button", { name: "Usar este cadastro: Caio Exemplo" }));
    await waitFor(() => expect(push).toHaveBeenCalledWith("/clientes/caio"));
    expect(created).toEqual([]);
  });

  it.each([true, false])("saves the labels after the customer (accepted: %s)", async (accepted) => {
    const changes: unknown[] = [];
    server.use(
      http.patch("*/api/contacts/:id/labels", async ({ request }) => {
        changes.push(await request.json());
        return accepted ? HttpResponse.json({ data: [vip] }) : refuse(422, "Etiqueta removida", "add");
      }),
    );
    open("?novo=1");
    await fill();
    await userEvent.click(screen.getByRole("button", { name: "Mais dados" }));
    await userEvent.click(await screen.findByRole("checkbox", { name: "VIP" }));
    await save();
    await waitFor(() => expect(push).toHaveBeenCalledWith(`/clientes/${bia.id}`));
    expect(changes).toEqual([{ add: [vip.id], remove: [] }]);
    expect(created).toHaveLength(1);
    expect(
      await screen.findByText(
        accepted ? "Cliente cadastrado." : "Cliente cadastrado, mas sem as etiquetas. Adicione em Perfil e origem.",
      ),
    ).toBeInTheDocument();
  });

  it("creates another person on purpose", async () => {
    const match = { id: "caio", name: "Caio Exemplo", whatsapp: "+5562999990000", reasons: ["name"] };
    server.use(http.post("*/api/contacts/matches", () => HttpResponse.json({ data: [match] })));
    open("?novo=1");
    await fill();
    await save();
    holdLeavingSheets();
    const anyway = await screen.findByRole("button", { name: /cadastrar mesmo assim/ });
    await userEvent.click(anyway);
    await waitFor(() => expect(created).toHaveLength(1));
    // On its way out it takes no second press, which would register the person twice.
    await waitFor(() => expect(anyway.closest("[inert]")).not.toBeNull());
    expect(anyway).toBeInTheDocument();
  });

  it("says that it failed after being discarded", async () => {
    const { release, fail } = heldRequest();
    server.use(http.post("*/api/contacts", fail));
    open("?novo=1");
    await fill();
    const unconfirmed = "O envio de “Novo cliente” pode ter sido salvo. Confira em Clientes antes de repetir.";
    await expectFailureAfterDiscarding(await sheet(), { title: "Novo cliente", release, unconfirmed });
  });

  it("says that the customer may have been registered after a lost answer, and reads the list again", async () => {
    server.use(http.post("*/api/contacts", () => HttpResponse.error()));
    open("?novo=1");
    await fill();
    const before = asked.length;
    await save();
    expect(await within(await sheet()).findByRole("alert")).toHaveTextContent(
      /^Não deu para confirmar se o cliente foi cadastrado\. Verifique sua conexão e toque de novo em Salvar: se ele já estiver em Clientes, você verá o cadastro antes\.$/,
    );
    await waitFor(() => expect(asked.length).toBeGreaterThan(before));
    // What the sentence promises. The notice about the deal is only for who was creating one.
    const match = { id: "caio", name: "Caio Exemplo", whatsapp: "+5562999990000", reasons: ["name"] };
    server.use(http.post("*/api/contacts/matches", () => HttpResponse.json({ data: [match] })));
    await save();
    expect(await screen.findByRole("heading", { name: "Esta pessoa já está cadastrada?" })).not.toHaveAccessibleDescription();
  });

  it("saves nothing when the check fails", async () => {
    server.use(http.post("*/api/contacts/matches", () => refuse(500)));
    open("?novo=1");
    await fill();
    await save();
    expect(await screen.findByText(/O problema é nosso/)).toBeInTheDocument();
    expect(created).toEqual([]);
    expect(document.querySelector("[data-unconfirmed]")).toBeNull();
  });

  it("returns the focus to the button that opened it", async () => {
    open();
    const button = screen.getByRole("button", { name: "Novo cliente" });
    await userEvent.click(button);
    await sheet();
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(button).toHaveFocus());
  });
});

describe("who referred someone", () => {
  const serve = (isOn: boolean) =>
    server.use(
      http.get("*/api/contacts", ({ request }) => {
        const params = new URL(request.url).searchParams;
        asked.push(params);
        if (params.has("referrals") && !isOn) return refuse(422, "Este filtro não está disponível.", "referrals");
        const data = [summary("bia", "Bia Inventada")];
        const meta = { page: 1, per_page: 20, total: 1 };
        return HttpResponse.json(isOn ? { data, meta, has_referrals: true } : { data, meta });
      }),
    );

  it("filters by it, also from the address, and clears it", async () => {
    serve(true);
    open("?indicou=1");
    const filter = await screen.findByRole("combobox", { name: "Indicações" });
    expect(filter).toHaveDisplayValue("Quem indicou alguém");
    expect(asked[0].get("referrals")).toBe("made");
    expect(screen.getByRole("button", { name: "Filtros (1)" })).toBeInTheDocument();
    await userEvent.selectOptions(filter, "Todos");
    await waitFor(() => expect(asked.at(-1)?.has("referrals")).toBe(false));
    await userEvent.selectOptions(filter, "Quem indicou alguém");
    await waitFor(() => expect(asked.at(-1)?.get("referrals")).toBe("made"));
  });

  it("stays while a CPF is searched, which does not use the filters", async () => {
    serve(true);
    open();
    await screen.findByRole("combobox", { name: "Indicações" });
    await userEvent.type(search(), "529.982.247-25");
    expect(await screen.findAllByText("Caio Exemplo")).not.toHaveLength(0);
    expect(screen.getByRole("combobox", { name: "Indicações" })).toBeInTheDocument();
  });

  it("does not offer it while the referrals are off, and an old address still shows the list", async () => {
    serve(false);
    open("?indicou=1");
    expect(await screen.findAllByText("Bia Inventada")).not.toHaveLength(0);
    expect(screen.queryByRole("combobox", { name: "Indicações" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Filtros" })).toBeInTheDocument();
  });
});

describe("Clientes que chegaram", () => {
  it("lists only them, with the mark, and goes back to everybody", async () => {
    open("?chegada=pendentes");
    // Table and cards.
    expect(await screen.findAllByText("Chegou agora")).toHaveLength(2);
    expect(asked[0].get("arrival")).toBe("pending");
    await userEvent.click(screen.getByRole("button", { name: "Ver todos os clientes" }));
    expect(search()).toHaveFocus();
    await waitFor(() => expect(asked.at(-1)?.has("arrival")).toBe(false));
    await waitFor(() => expect(screen.queryByText("Chegou agora")).not.toBeInTheDocument());
    expect(screen.queryByText("Clientes que chegaram")).not.toBeInTheDocument();
  });

  it("says that everybody was told and checked when nobody is left", async () => {
    server.use(http.get("*/api/contacts", () => list([])));
    open("?chegada=pendentes");
    expect(await screen.findByText("Você já avisou e conferiu todos.")).toBeInTheDocument();
    expect(screen.queryByText(/Nada encontrado/)).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Ver todos os clientes" })).toBeInTheDocument();
  });

  it.each([
    ["everybody", "?chegada=pendentes", "Você já avisou e conferiu todos.", "Nenhum cliente ainda"],
    ["another filter", "?chegada=pendentes&perfil=comprador", "Nada encontrado com estes filtros", "Você já avisou e conferiu todos."],
  ])("says nothing false while the list of %s is loading", async (_, from, before, after) => {
    const { promise: held, resolve: release } = Promise.withResolvers<void>();
    let isFirst = true;
    server.use(
      http.get("*/api/contacts", async () => {
        if (!isFirst) await held;
        isFirst = false;
        return list([]);
      }),
    );
    open(from);
    await screen.findByText(before);
    if (from.includes("perfil")) await userEvent.selectOptions(screen.getByLabelText("Perfil"), "");
    else await userEvent.click(screen.getByRole("button", { name: "Ver todos os clientes" }));
    await waitFor(() => expect(screen.queryByText(before)).not.toBeInTheDocument());
    expect(screen.queryByText(after)).not.toBeInTheDocument();
    release();
    // On the screen, and for the screen reader.
    expect((await screen.findAllByText(after)).length).toBeGreaterThan(0);
  });

  it("does not mark who a search by document found, because it does not use the filter", async () => {
    open("?chegada=pendentes");
    await screen.findAllByText("Chegou agora");
    await userEvent.type(search(), "529.982.247-25{Enter}");
    expect(await screen.findAllByText("Caio Exemplo")).not.toHaveLength(0);
    expect(screen.queryByText("Chegou agora")).not.toBeInTheDocument();
  });
});
