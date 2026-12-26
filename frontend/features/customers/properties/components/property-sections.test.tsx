import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { useState } from "react";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { renderSignedIn } from "@/features/customers/shared/components/test-support";
import type { components } from "@/lib/api/schema";
import { server } from "@/test/server";
import type { PropertyMatch, PropertyOwner } from "../api/use-property";
import { OwnersSection } from "./owners-section";
import { RegistryNumberSection } from "./registry-number-section";

type PropertyListing = components["schemas"]["PropertyListingDto"];

const broker = ["customer:read", "customer:write", "customer:document", "property:read", "property:write"];
const without = (...gone: string[]) => broker.filter((permission) => !gone.includes(permission));
const owner = (contact_id: string, name: string, is_removed = false): PropertyOwner => ({
  contact_id,
  name,
  whatsapp: "+5562999990000",
  is_removed,
});
const bia = owner("bia", "Bia Inventada");
const caio = owner("caio", "Caio Exemplo");
const refuse = (status: number, message = "Erro", field: string | null = null, code = "error") =>
  HttpResponse.json({ error: { code, field, message } }, { status });

let owners: PropertyOwner[];
let version: number;
let masked: string | null;
let sent: { path: string; body: unknown }[];
let matches: { people: object[]; properties: PropertyMatch[] };

function Page({ onMissing }: { onMissing?: (id: string, solve: (() => void) | null) => void }) {
  const [seen, setSeen] = useState(3);
  return (
    <>
      <OwnersSection id="proprietarios" title="Proprietários" property={{ id: "imovel", version: seen }} onMissing={onMissing} />
      <RegistryNumberSection id="matricula" title="Matrícula" property={{ id: "imovel", version: seen }} />
      <button onClick={() => setSeen(version)}>Atualizar a página</button>
      <Toaster />
    </>
  );
}

const open = (permissions = broker) =>
  renderSignedIn(<Page />, permissions, "individual", true);
const section = (name: string) => screen.findByRole("region", { name });
const press = async (name: string | RegExp) => userEvent.click(await screen.findByRole("button", { name }));
// Holds the answer of a request until it is released.
function hold(method: "get" | "post" | "put", path: string, answer: () => Response) {
  let release = () => {};
  const held = new Promise<void>((resolve) => (release = resolve));
  const asked = vi.fn();
  const answered = vi.fn();
  server.use(
    http[method](path, async ({ request }) => {
      const body = await request.clone().text();
      sent.push({ path: `${request.method} ${new URL(request.url).pathname}`, body: body ? JSON.parse(body) : null });
      asked();
      await held;
      answered();
      return answer();
    }),
  );
  return {
    asked: () => waitFor(() => expect(asked).toHaveBeenCalled()),
    async release() {
      release();
      await waitFor(() => expect(answered).toHaveBeenCalled());
      await new Promise((resolve) => setTimeout(resolve, 50));
    },
  };
}
const discard = async () => {
  await press("Cancelar");
  await press("Descartar");
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
};
const bodyOf = (path: string) => sent.filter((one) => one.path === path).map(({ body }) => body);

afterEach(() => {
  toast.dismiss();
});

beforeEach(() => {
  owners = [bia];
  version = 3;
  masked = "••.•45";
  sent = [];
  matches = { people: [], properties: [] };
  server.use(
    http.all("*", async ({ request }) => {
      if (request.method !== "GET") {
        const body = await request.clone().text();
        sent.push({ path: `${request.method} ${new URL(request.url).pathname}`, body: body ? JSON.parse(body) : null });
      }
    }),
    http.get("*/api/properties/imovel/owners", () => HttpResponse.json({ data: { property_version: version, owners } })),
    http.put<never, { version: number; contact_ids: string[] }>("*/api/properties/imovel/owners", async ({ request }) => {
      const body = await request.json();
      if (body.version !== version) return refuse(409, "Mudou", null, "conflict");
      version += 1;
      owners = body.contact_ids.map((id) => [bia, caio].find((one) => one.contact_id === id) ?? owner(id, "Nova Pessoa"));
      return HttpResponse.json({ data: { property_version: version, owners } });
    }),
    http.get("*/api/properties/imovel/registry-number", () =>
      HttpResponse.json({ data: { property_version: version, masked } }),
    ),
    http.put("*/api/properties/imovel/registry-number", () => {
      version += 1;
      masked = "••.•99";
      return HttpResponse.json({ data: { property_version: version, masked } });
    }),
    http.post("*/api/properties/imovel/registry-number/reveals", () => HttpResponse.json({ data: { value: "12.345" } })),
    http.post("*/api/properties/matches/registry-number", () => HttpResponse.json({ data: matches.properties })),
    http.get("*/api/contacts", ({ request }) => {
      const text = new URL(request.url).searchParams.get("text") ?? "";
      const found = [bia, caio].filter(({ name }) => name.startsWith(text));
      const data = found.map(({ contact_id: id, name, whatsapp }) => ({ id, name, whatsapp, profiles: [] }));
      return HttpResponse.json({ data, meta: { page: 1, per_page: 5, total: data.length } });
    }),
    http.post("*/api/contacts/matches", () => HttpResponse.json({ data: matches.people })),
    http.post("*/api/contacts", () => HttpResponse.json({ data: { id: "nova", version: 1 } }, { status: 201 })),
  );
});

it("shows who the reader does not see without a link, and without a way to take them out", async () => {
  const unseen = { ...owner("", "Rui Inventado"), contact_id: null, reference: "linha" };
  owners = [bia, unseen];
  open();
  const people = within(await section("Proprietários"));
  expect(await people.findByRole("link", { name: "Bia Inventada" })).toHaveAttribute("href", "/clientes/bia");
  expect(people.getByText("Rui Inventado")).toBeInTheDocument();
  expect(people.queryByRole("link", { name: "Rui Inventado" })).not.toBeInTheDocument();
  expect(people.getAllByRole("button", { name: /Tirar/ })).toHaveLength(1);
  expect(people.getByText("Só o titular ou um administrador pode tirar quem não é seu cliente.")).toBeInTheDocument();
  expect(document.body.innerHTML).not.toContain("/clientes/linha");
});

it("changes nothing when the API says so of this property", async () => {
  const listing = { belongs_to: "agency" as const, is_captor: true, sees_everything: true, can_edit: false, can_change_captor: false };
  const property = { id: "imovel", version: 3, listing };
  renderSignedIn(
    <>
      <OwnersSection id="proprietarios" title="Proprietários" property={property} />
      <RegistryNumberSection id="matricula" title="Matrícula" property={property} />
    </>,
    broker,
    "agency",
    true,
  );
  expect(await screen.findByRole("link", { name: "Bia Inventada" })).toBeInTheDocument();
  expect(await screen.findByRole("button", { name: /Mostrar/ })).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: /Tirar|Adicionar|Editar|Alterar/ })).not.toBeInTheDocument();
});

it("reads the overview again when a change of the owners is refused", async () => {
  const { client } = open();
  const overview = ["properties", "record", "imovel", "overview"];
  client.setQueryData(overview, "read before");
  server.use(http.put("*/api/properties/imovel/owners", () => refuse(403, "Sem permissão", null, "forbidden")));
  await press(/Tirar deste imóvel/);
  await press("Tirar");
  await waitFor(() => expect(client.getQueryState(overview)?.isInvalidated).toBe(true));
});

describe("owners", () => {
  const sheet = () => screen.findByRole("dialog", { name: "Adicionar proprietário" });
  const search = async (text: string) => userEvent.type(await screen.findByLabelText("Buscar cliente"), text);
  const fillNew = async () => {
    await press("Cadastrar novo cliente");
    await userEvent.type(await screen.findByLabelText("Nome"), "Nova Pessoa");
    await userEvent.type(screen.getByLabelText("WhatsApp"), "62988887777");
  };

  it("links each one to the record, and not the removed one", async () => {
    owners = [bia, owner("saiu", "Pessoa Fora", true)];
    open();
    const list = within(await section("Proprietários"));
    expect(await list.findByRole("link", { name: "Bia Inventada" })).toHaveAttribute("href", "/clientes/bia");
    expect(list.queryByRole("link", { name: "Pessoa Fora" })).not.toBeInTheDocument();
    expect(list.getByText("Cliente removido")).toBeInTheDocument();
  });

  it("writes to each one and calls them, and not the removed one", async () => {
    owners = [bia, owner("saiu", "Pessoa Fora", true)];
    open();
    const list = within(await section("Proprietários"));
    expect(await list.findByRole("link", { name: "Escrever no WhatsApp: Bia Inventada (abre em nova aba)" })).toHaveAttribute(
      "href",
      "https://wa.me/5562999990000",
    );
    expect(list.getByRole("link", { name: "Ligar: Bia Inventada" })).toHaveAttribute("href", "tel:+5562999990000");
    expect(list.queryByRole("link", { name: /Pessoa Fora/ })).not.toBeInTheDocument();
  });

  it("adds a customer who exists, and never one who is there already", async () => {
    open();
    await press("Adicionar proprietário");
    expect(within(await sheet()).getByText("O proprietário entra em Clientes. Isso não cria um negócio.")).toBeInTheDocument();
    await search("Bia");
    expect(await screen.findByText(/Já é proprietário/)).toBeInTheDocument();
    expect(within(await sheet()).queryByRole("button", { name: /Bia Inventada/ })).not.toBeInTheDocument();
    await userEvent.clear(screen.getByLabelText("Buscar cliente"));
    await search("Caio");
    await press(/Caio Exemplo/);
    await waitFor(() => expect(screen.getByRole("button", { name: "Salvar" })).toHaveFocus());
    await press("Salvar");
    expect(await screen.findByText("Proprietário adicionado.")).toBeInTheDocument();
    expect(bodyOf("PUT /api/properties/imovel/owners")).toEqual([{ version: 3, contact_ids: ["bia", "caio"] }]);
    await waitFor(() => expect(document.getElementById("proprietario-caio")).toHaveFocus());
  });

  it("registers a new customer with the source already chosen, and creates no deal", async () => {
    open();
    await press("Adicionar proprietário");
    await fillNew();
    expect(screen.getByLabelText("Origem (opcional)")).toHaveValue("capture");
    await press("Salvar");
    expect(await screen.findByRole("link", { name: "Nova Pessoa" })).toHaveAttribute("href", "/clientes/nova");
    expect(bodyOf("POST /api/contacts")).toEqual([{ name: "Nova Pessoa", whatsapp: "+5562988887777", source: "capture" }]);
    expect(bodyOf("PUT /api/properties/imovel/owners")).toEqual([{ version: 3, contact_ids: ["bia", "nova"] }]);
    expect(sent.some(({ path }) => path.includes("/deals"))).toBe(false);
  });

  const agency = { belongs_to: "agency" as const, is_captor: true, sees_everything: true, can_edit: true, can_change_captor: false };
  const openIn = (listing: PropertyListing) =>
    renderSignedIn(
      <>
        <OwnersSection id="proprietarios" title="Proprietários" property={{ id: "imovel", version: 3, listing }} />
        <Toaster />
      </>,
      broker,
      "agency",
      true,
    );
  const question = "Quem trouxe este cliente?";

  it("asks who brought a new customer to a property of the agency, and sends it", async () => {
    openIn(agency);
    await press("Adicionar proprietário");
    await fillNew();
    await press("Salvar");
    expect(await screen.findByText("Diga quem trouxe este cliente.")).toBeInTheDocument();
    expect(bodyOf("POST /api/contacts")).toEqual([]);
    await userEvent.click(within(screen.getByRole("radiogroup", { name: question })).getByRole("radio", { name: "Eu trouxe" }));
    await press("Salvar");
    expect(await screen.findByText("Proprietário adicionado.")).toBeInTheDocument();
    expect(bodyOf("POST /api/contacts")).toEqual([
      { name: "Nova Pessoa", whatsapp: "+5562988887777", ownership: "me", source: "capture" },
    ]);
  });

  it("registers as brought by the captor, without asking, in a property of their own", async () => {
    openIn({ ...agency, belongs_to: "captor" });
    await press("Adicionar proprietário");
    await fillNew();
    expect(screen.getByText("Este cliente entra como trazido por você.")).toBeInTheDocument();
    expect(screen.queryByRole("radiogroup", { name: question })).not.toBeInTheDocument();
    await press("Salvar");
    expect(await screen.findByText("Proprietário adicionado.")).toBeInTheDocument();
    expect(bodyOf("POST /api/contacts")).toEqual([
      { name: "Nova Pessoa", whatsapp: "+5562988887777", ownership: "me", source: "capture" },
    ]);
  });

  it("are changed only by the captor in a broker's own property, and the others read whom to ask", async () => {
    openIn({ ...agency, belongs_to: "captor", is_captor: false, captor: { name: "Caio Exemplo" } });
    const people = within(await section("Proprietários"));
    expect(await people.findByRole("link", { name: "Bia Inventada" })).toBeInTheDocument();
    expect(people.getByText("Neste imóvel só entram clientes trazidos por Caio Exemplo. Para incluir alguém novo, peça a essa pessoa.")).toBeInTheDocument();
    expect(people.queryByRole("button")).not.toBeInTheDocument();
  });

  it("are not said to be missing to who cannot add one", async () => {
    owners = [];
    const onMissing = vi.fn();
    const property = { id: "imovel", version: 3, listing: { ...agency, belongs_to: "captor" as const, is_captor: false } };
    renderSignedIn(
      <OwnersSection id="proprietarios" title="Proprietários" property={property} onMissing={onMissing} />,
      broker,
      "agency",
      true,
    );
    expect(await screen.findByText("Nenhum proprietário informado.")).toBeInTheDocument();
    expect(onMissing).not.toHaveBeenCalled();
  });

  it("asks whether the new one is a customer who is already there", async () => {
    matches.people = [{ id: "caio", name: "Caio Exemplo", whatsapp: "+5562988887777", reasons: ["whatsapp"] }];
    open();
    await press("Adicionar proprietário");
    await fillNew();
    await press("Salvar");
    await press("Usar este cadastro: Caio Exemplo");
    expect(await screen.findByText("Proprietário adicionado.")).toBeInTheDocument();
    expect(bodyOf("POST /api/contacts")).toEqual([]);
    expect(bodyOf("PUT /api/properties/imovel/owners")).toEqual([{ version: 3, contact_ids: ["bia", "caio"] }]);
  });

  it("asks again who the new one is after a lost answer, instead of registering twice", async () => {
    matches.people = [{ id: "caio", name: "Caio Exemplo", whatsapp: "+5562988887777", reasons: ["whatsapp"] }];
    let registered = 0;
    server.use(
      http.post("*/api/contacts", () => {
        registered++;
        return HttpResponse.error();
      }),
    );
    open();
    await press("Adicionar proprietário");
    await fillNew();
    await press("Salvar");
    await press("É outra pessoa: cadastrar mesmo assim");
    expect(await within(await sheet()).findByRole("alert")).toHaveTextContent(
      /^Não deu para confirmar se o cliente foi cadastrado\. Verifique sua conexão e toque de novo em Salvar: se ele já estiver em Clientes, você verá o cadastro antes\.$/,
    );
    await press("Salvar");
    expect(await screen.findByRole("button", { name: "Usar este cadastro: Caio Exemplo" })).toBeInTheDocument();
    expect(registered).toBe(1);
  });

  it("registers the person only once when the property changed meanwhile", async () => {
    open();
    await press("Adicionar proprietário");
    await fillNew();
    version = 7;
    owners = [caio];
    await press("Salvar");
    await press("Recarregar");
    await waitFor(() => expect(screen.queryByRole("button", { name: "Recarregar" })).not.toBeInTheDocument());
    expect(within(await sheet()).getByText("Nova Pessoa")).toBeInTheDocument();
    await press("Salvar");
    expect(await screen.findByText("Proprietário adicionado.")).toBeInTheDocument();
    expect(bodyOf("POST /api/contacts")).toHaveLength(1);
    expect(bodyOf("PUT /api/properties/imovel/owners").at(-1)).toEqual({ version: 7, contact_ids: ["caio", "nova"] });
  });

  it("registers nobody when the sheet was discarded during the search for a repeated one", async () => {
    const search = hold("post", "*/api/contacts/matches", () => HttpResponse.json({ data: [] }));
    open();
    await press("Adicionar proprietário");
    await fillNew();
    await press("Salvar");
    await search.asked();
    await discard();
    await search.release();
    expect(sent.map(({ path }) => path)).toEqual(["POST /api/contacts/matches"]);
  });

  it.each([
    ["was discarded", true],
    ["asks whether to discard", false],
  ])("does not add the new customer when the sheet %s during the registration, and says where they are", async (_, discards) => {
    const registration = hold("post", "*/api/contacts", () =>
      HttpResponse.json({ data: { id: "nova", version: 1 } }, { status: 201 }),
    );
    open();
    await press("Adicionar proprietário");
    await fillNew();
    await press("Salvar");
    await registration.asked();
    if (discards) await discard();
    else await press("Cancelar");
    await registration.release();
    expect(
      await screen.findByText("O cadastro de Nova Pessoa ficou em Clientes, mas não entrou neste imóvel."),
    ).toBeInTheDocument();
    expect(bodyOf("PUT /api/properties/imovel/owners")).toEqual([]);
    if (discards) return;
    await press("Continuar editando");
    expect(screen.getByText(/^Este cadastro já está em Clientes/)).toBeInTheDocument();
    await press("Salvar");
    expect(await screen.findByText("Proprietário adicionado.")).toBeInTheDocument();
    expect(bodyOf("POST /api/contacts")).toHaveLength(1);
    expect(bodyOf("PUT /api/properties/imovel/owners")).toEqual([{ version: 3, contact_ids: ["bia", "nova"] }]);
  });

  it("says where the new customer is when the link fails after the sheet was discarded", async () => {
    const link = hold("put", "*/api/properties/imovel/owners", () => refuse(409, "Mudou", null, "conflict"));
    open();
    await press("Adicionar proprietário");
    await fillNew();
    await press("Salvar");
    await link.asked();
    await discard();
    await link.release();
    expect(await screen.findByText(/^O cadastro de Nova Pessoa ficou em Clientes/)).toBeInTheDocument();
    expect(screen.getByText(/falhou depois que você fechou/)).toBeInTheDocument();
  });

  it.each([
    ["the server failed", () => refuse(503)],
    ["the network fell", () => HttpResponse.error()],
  ])("does not say that the customer is out of the property when %s after the discard", async (_, answer) => {
    const link = hold("put", "*/api/properties/imovel/owners", answer);
    open();
    await press("Adicionar proprietário");
    await fillNew();
    await press("Salvar");
    await link.asked();
    await discard();
    await link.release();
    expect(
      await screen.findByText("Não deu para confirmar se o proprietário entrou neste imóvel. Confira em Proprietários."),
    ).toBeInTheDocument();
    expect(screen.queryByText(/não entrou neste imóvel|falhou depois/)).not.toBeInTheDocument();
  });

  it("does not close the sheet that was opened again when a late save ends", async () => {
    const link = hold("put", "*/api/properties/imovel/owners", () =>
      HttpResponse.json({ data: { property_version: 4, owners: [bia, caio] } }),
    );
    open();
    await press("Adicionar proprietário");
    await search("Caio");
    await press(/Caio Exemplo/);
    await press("Salvar");
    await link.asked();
    await discard();
    await press("Adicionar proprietário");
    await link.release();
    expect(await screen.findByText("Proprietário adicionado.")).toBeInTheDocument();
    expect(await sheet()).toBeInTheDocument();
    await press("Cancelar");
    await waitFor(() => expect(screen.getByRole("button", { name: "Adicionar proprietário" })).toHaveFocus());
  });

  it("takes one out only once, and says that it is saving", async () => {
    owners = [bia, caio];
    const removal = hold("put", "*/api/properties/imovel/owners", () => {
      owners = [caio];
      version = 4;
      return HttpResponse.json({ data: { property_version: version, owners } });
    });
    open();
    await press("Tirar deste imóvel: Bia Inventada");
    await press("Tirar");
    await removal.asked();
    await press("Tirando…: Bia Inventada");
    await press("Tirar deste imóvel: Caio Exemplo");
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    await removal.release();
    expect(await screen.findByText("Proprietário removido do imóvel.")).toBeInTheDocument();
    expect(bodyOf("PUT /api/properties/imovel/owners")).toEqual([{ version: 3, contact_ids: ["caio"] }]);
    expect(screen.getByRole("button", { name: "Tirar deste imóvel: Caio Exemplo" })).toHaveAttribute("aria-disabled", "false");
  });

  it("takes one out after asking, and the focus goes to the next one or to the title", async () => {
    owners = [bia, caio];
    open();
    await press("Tirar deste imóvel: Bia Inventada");
    expect(await screen.findByRole("alertdialog", { name: "Tirar Bia Inventada deste imóvel?" })).toHaveAccessibleDescription(
      "O cadastro do cliente continua. As autorizações que ele já deu não mudam.",
    );
    await press("Tirar");
    expect(await screen.findByText("Proprietário removido do imóvel.")).toBeInTheDocument();
    await waitFor(() => expect(document.getElementById("proprietario-caio")).toHaveFocus());
    await press("Tirar deste imóvel: Caio Exemplo");
    await press("Tirar");
    expect(await screen.findByText("Nenhum proprietário informado.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("heading", { name: "Proprietários" })).toHaveFocus());
    expect(bodyOf("PUT /api/properties/imovel/owners")).toEqual([
      { version: 3, contact_ids: ["caio"] },
      { version: 4, contact_ids: [] },
    ]);
  });

  it("takes an owner out when only the answer was lost, and keeps the version that was read", async () => {
    owners = [bia, caio];
    server.use(
      http.put(
        "*/api/properties/imovel/owners",
        () => {
          owners = [caio];
          version = 4;
          return HttpResponse.error();
        },
        { once: true },
      ),
    );
    open();
    await press("Tirar deste imóvel: Bia Inventada");
    await press("Tirar");
    expect(await screen.findByText("Proprietário removido do imóvel.")).toBeInTheDocument();
    await waitFor(() => expect(document.getElementById("proprietario-caio")).toHaveFocus());
    await press("Tirar deste imóvel: Caio Exemplo");
    await press("Tirar");
    expect(await screen.findByText("Nenhum proprietário informado.")).toBeInTheDocument();
    expect(bodyOf("PUT /api/properties/imovel/owners").at(-1)).toEqual({ version: 4, contact_ids: [] });
  });

  it("says that an owner may have been taken out when the list still has them", async () => {
    owners = [bia, caio];
    server.use(http.put("*/api/properties/imovel/owners", () => HttpResponse.error()));
    open();
    await press("Tirar deste imóvel: Bia Inventada");
    await press("Tirar");
    expect(
      await screen.findByText(
        "Não deu para confirmar se o proprietário Bia Inventada foi removido do imóvel. Verifique sua conexão e confira os proprietários do imóvel antes de repetir.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tirar deste imóvel: Bia Inventada" })).toBeInTheDocument();
  });

  it("does not say that an owner was taken out when it may be the one who is not seen any more", async () => {
    owners = [bia, caio];
    server.use(
      http.put("*/api/properties/imovel/owners", () => {
        owners = [{ ...bia, contact_id: null, reference: "linha" }, caio];
        return HttpResponse.error();
      }),
    );
    open();
    await press("Tirar deste imóvel: Bia Inventada");
    await press("Tirar");
    expect(await screen.findByText(/^Não deu para confirmar se o proprietário Bia Inventada foi removido/)).toBeInTheDocument();
    expect(screen.queryByText("Proprietário removido do imóvel.")).not.toBeInTheDocument();
  });

  // The first may reach the server after its answer was given up, and be what refuses the second.
  it("still says that an owner may have been taken out when the next try is refused", async () => {
    owners = [bia, caio];
    let answers = 0;
    server.use(
      http.put("*/api/properties/imovel/owners", () => {
        answers += 1;
        return answers === 1 ? HttpResponse.error() : refuse(409, "Conflito", null, "conflict");
      }),
    );
    open();
    const doubt = /^Não deu para confirmar se .*Bia Inventada.* foi removido do imóvel\./;
    for (const times of [1, 2]) {
      await press("Tirar deste imóvel: Bia Inventada");
      await press("Tirar");
      await waitFor(() => expect(answers).toBe(times));
      expect(await screen.findByText(doubt)).toBeInTheDocument();
      await waitFor(() => expect(screen.getByRole("button", { name: "Tirar deste imóvel: Bia Inventada" })).toBeInTheDocument());
    }
    expect(await screen.findByText(doubt)).toBeInTheDocument();
    expect(screen.queryByText(/não foi salva/)).not.toBeInTheDocument();
  });

  it("leaves the focus where the person went while the owner was being taken out", async () => {
    owners = [bia, caio];
    const removal = hold("put", "*/api/properties/imovel/owners", () => {
      owners = [caio];
      version = 4;
      return HttpResponse.json({ data: { property_version: version, owners } });
    });
    const { client } = open();
    await press("Tirar deste imóvel: Bia Inventada");
    await press("Tirar");
    await removal.asked();
    const other = screen.getByRole("button", { name: "Adicionar proprietário" });
    other.focus();
    await removal.release();
    await waitFor(() => expect(screen.queryByRole("link", { name: "Bia Inventada" })).not.toBeInTheDocument());
    expect(other).toHaveFocus();
    await userEvent.click(document.body);
    owners = [bia, caio];
    version = 5;
    await act(() => client.invalidateQueries());
    expect(await screen.findByRole("link", { name: "Bia Inventada" })).toBeInTheDocument();
    expect(document.body).toHaveFocus();
  });

  it.each([
    ["the next one", [caio], () => document.getElementById("proprietario-caio")],
    ["the title when the next one is gone too", [], () => screen.getByRole("heading", { name: "Proprietários" })],
  ])("takes the focus to %s when somebody else had taken the owner out", async (_, left, target) => {
    owners = [bia, caio];
    open();
    await press("Tirar deste imóvel: Bia Inventada");
    version = 5;
    owners = left;
    await press("Tirar");
    expect(await screen.findByText(/^Sua alteração não foi salva/)).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("link", { name: "Bia Inventada" })).not.toBeInTheDocument());
    await waitFor(() => expect(target()).toHaveFocus());
  });

  it.each([
    ["was refused", () => refuse(500)],
    ["had no answer", () => HttpResponse.error()],
  ])("forgets the removal that %s when the owner is still there", async (_, answer) => {
    owners = [bia, caio];
    server.use(http.put("*/api/properties/imovel/owners", answer));
    const { client } = open();
    await press("Tirar deste imóvel: Bia Inventada");
    await press("Tirar");
    await waitFor(() => expect(document.querySelector("[data-sonner-toast]")).toBeInTheDocument());
    await waitFor(() => expect(client.isFetching()).toBe(0));
    await userEvent.click(document.body);
    owners = [caio];
    version = 5;
    await act(() => client.invalidateQueries());
    await waitFor(() => expect(screen.queryByRole("link", { name: "Bia Inventada" })).not.toBeInTheDocument());
    expect(document.body).toHaveFocus();
  });

  it("changes nothing when the property changed before the removal, and shows it as it is", async () => {
    owners = [bia, caio];
    open();
    await press("Tirar deste imóvel: Bia Inventada");
    version = 5;
    owners = [bia];
    await press("Tirar");
    expect(await screen.findByText(/^Sua alteração não foi salva/)).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("link", { name: "Caio Exemplo" })).not.toBeInTheDocument());
    expect(screen.getByRole("link", { name: "Bia Inventada" })).toBeInTheDocument();
  });

  describe("when the property has none", () => {
    const onMissing = vi.fn<(id: string, solve: (() => void) | null) => void>();
    const show = (permissions = broker) =>
      renderSignedIn(<Page onMissing={onMissing} />, permissions, "individual", true);

    beforeEach(() => {
      onMissing.mockReset();
      owners = [];
    });

    it("says so, leads to the button that adds one, and takes it back when there is one", async () => {
      show();
      await screen.findByText("Nenhum proprietário informado.");
      expect(onMissing).toHaveBeenCalledExactlyOnceWith("proprietarios", expect.any(Function));
      act(() => onMissing.mock.calls[0]![1]!());
      expect(screen.getByRole("button", { name: "Adicionar proprietário" })).toHaveFocus();
      await press("Adicionar proprietário");
      await search("Caio");
      await press(/Caio Exemplo/);
      await press("Salvar");
      await screen.findByText("Proprietário adicionado.");
      expect(onMissing).toHaveBeenLastCalledWith("proprietarios", null);
    });

    it("says nothing with an owner", async () => {
      owners = [bia];
      show();
      await screen.findByRole("link", { name: "Bia Inventada" });
      expect(onMissing).not.toHaveBeenCalled();
    });

    it("says nothing while the list loads, nor when it fails", async () => {
      const list = hold("get", "*/api/properties/imovel/owners", () => refuse(500));
      show();
      await list.asked();
      expect(onMissing).not.toHaveBeenCalled();
      await list.release();
      await screen.findByText("Não foi possível carregar os proprietários.");
      expect(onMissing).not.toHaveBeenCalled();
    });

    it.each(["customer:read", "property:write"])("says nothing without %s", async (permission) => {
      show(without(permission));
      await screen.findByText("terminado em 45");
      if (permission === "property:write") await screen.findByText("Nenhum proprietário informado.");
      expect(onMissing).not.toHaveBeenCalled();
    });
  });

  it("stops at ten", async () => {
    owners = Array.from({ length: 10 }, (_, index) => owner(`dono-${index}`, `Pessoa ${index}`));
    open();
    expect(await screen.findByText("Este imóvel já tem o máximo de proprietários.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Adicionar proprietário" })).not.toBeInTheDocument();
  });

  it("reads the owners again when another section moved the version", async () => {
    open();
    await screen.findByRole("link", { name: "Bia Inventada" });
    version = 9;
    owners = [caio];
    await press("Atualizar a página");
    expect(await screen.findByRole("link", { name: "Caio Exemplo" })).toBeInTheDocument();
  });
});

describe("the registry number", () => {
  const field = () => screen.findByLabelText("Número da matrícula", { selector: "input" });

  it("is masked, shown only when asked, and forgotten when it changes", async () => {
    open();
    const block = within(await section("Matrícula"));
    expect(await block.findByText("terminado em 45")).toBeInTheDocument();
    expect(block.getByText("Cada consulta fica registrada na auditoria.")).toBeInTheDocument();
    await press("Mostrar Número da matrícula");
    expect(await block.findByText("12.345")).toBeInTheDocument();
    await press("Alterar Número da matrícula");
    await userEvent.type(await field(), "12.399");
    await press("Salvar");
    expect(await screen.findByText("Dados salvos.")).toBeInTheDocument();
    expect(bodyOf("PUT /api/properties/imovel/registry-number")).toEqual([{ version: 3, registry_number: "12.399" }]);
    expect(await block.findByText("terminado em 99")).toBeInTheDocument();
    expect(screen.queryByText("12.345")).not.toBeInTheDocument();
  });

  it("asks before saving the number of another property, and starts again when it changes", async () => {
    matches.properties = [{ id: "outro", code: "IM-0031", title: "Casa Exemplo", district: "Centro", reason: "address" }];
    open();
    await press("Alterar Número da matrícula");
    await userEvent.type(await field(), "12.399");
    await press("Salvar");
    const again = await screen.findByRole("button", { name: "Salvar mesmo assim" });
    const link = screen.getByRole("link", { name: /IM-0031, Casa Exemplo/ });
    expect(link).toHaveAttribute("target", "_blank");
    expect(link.closest("[tabindex='-1']")).toHaveFocus();
    expect(bodyOf("PUT /api/properties/imovel/registry-number")).toEqual([]);
    expect(bodyOf("POST /api/properties/matches/registry-number")).toEqual([
      { registry_number: "12.399", except_id: "imovel" },
    ]);
    await userEvent.type(await field(), "0");
    expect(screen.queryByRole("link", { name: /IM-0031/ })).not.toBeInTheDocument();
    expect(again).toHaveTextContent("Salvar");
    await press("Salvar");
    await press("Salvar mesmo assim");
    await waitFor(() =>
      expect(bodyOf("PUT /api/properties/imovel/registry-number")).toEqual([{ version: 3, registry_number: "12.3990" }]),
    );
  });

  it("saves nothing when the sheet was discarded during the search for the same number", async () => {
    const search = hold("post", "*/api/properties/matches/registry-number", () => HttpResponse.json({ data: [] }));
    open();
    await press("Alterar Número da matrícula");
    await userEvent.type(await field(), "12.399");
    await press("Salvar");
    await search.asked();
    await discard();
    expect(screen.getByRole("button", { name: "Alterar Número da matrícula" })).toHaveFocus();
    await search.release();
    expect(bodyOf("PUT /api/properties/imovel/registry-number")).toEqual([]);
  });

  it("offers to inform it when there is none", async () => {
    masked = null;
    open();
    expect(await within(await section("Matrícula")).findByText("Nenhuma matrícula informada.")).toBeInTheDocument();
    await press("Informar matrícula");
    expect(await field()).toHaveValue("");
    expect(screen.queryByText(/salvar em branco/)).not.toBeInTheDocument();
  });
});

describe("who sees and changes", () => {
  it("asks nothing about documents without that permission", async () => {
    open(without("customer:document"));
    await section("Proprietários");
    expect(screen.queryByRole("region", { name: "Matrícula" })).not.toBeInTheDocument();
  });

  it("shows no owner to who does not see customers", async () => {
    open(["property:read"]);
    await screen.findByRole("button", { name: "Atualizar a página" });
    expect(screen.queryByRole("heading")).not.toBeInTheDocument();
  });

  it("only reads without the permission to change properties", async () => {
    open(without("property:write"));
    await screen.findByRole("link", { name: "Bia Inventada" });
    await screen.findByText("terminado em 45");
    const buttons = screen.getAllByRole("button").map(({ textContent }) => textContent);
    expect(buttons).toEqual(["Mostrar Número da matrícula", "Atualizar a página"]);
  });

  it("fails one section at a time", async () => {
    server.use(http.get("*/api/properties/imovel/owners", () => refuse(500)));
    open();
    expect(await screen.findByText("Não foi possível carregar os proprietários.")).toBeInTheDocument();
    expect(await screen.findByText("terminado em 45")).toBeInTheDocument();
  });
});
