import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { delay, http, HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import type { FoundProperty, PropertySlots } from "@/features/customers/shared/components/property-slots";
import { member, renderSignedIn, serveMembers } from "@/features/customers/shared/components/test-support";
import type { components } from "@/lib/api/schema";
import { server } from "@/test/server";
import { DealPage } from "./deal-page";
import { bia, caio, lead, openDeal, refuse, serveDeal } from "./test-support";
import { openRowsWhenShown } from "@/features/customers/shared/components/open-rows";

type Schemas = components["schemas"];

vi.mock("next/navigation", () => ({ useRouter: () => ({ replace: vi.fn(), push: vi.fn(), back: vi.fn() }) }));

const flat: FoundProperty = {
  id: "0193e0a0-0000-7000-8000-0000000000f1",
  code: "IM-0042",
  title: "Apartamento de 3 quartos, Setor Bueno",
  use: "commercial",
  type: "Apartamento",
  sale_price_cents: 65_000_000,
};
const linked = { id: flat.id, code: flat.code, is_removed: false, lacks_owner_in_deal: true };
const rui = { contact_id: "0193e0a0-0000-7000-8000-0000000000c1", name: "Rui Inventado" };
const toAsk = "O proprietário do imóvel não está neste negócio. Peça ao titular ou a um administrador para incluir.";
const buyer = { contact_id: bia.contact_id, role: "buyer" };

const slots: PropertySlots = {
  Search: ({ initialText, onPick, error, ref }) => (
    <label>
      Buscar imóvel
      <input ref={ref} defaultValue={initialText} />
      <span>{error}</span>
      <button type="button" onClick={() => onPick(found)}>
        {flat.title}
      </button>
    </label>
  ),
  Linked: ({ id, code }) => <a href={`/imoveis/${id}`}>{code}</a>,
};

let deal: Schemas["DealDto"];
let found: FoundProperty;
let changes: Record<string, unknown>[];
let owners: { contact_id: string | null; name: string }[];

const permissions = ["customer:read", "customer:write", "deal:close", "property:read", "property:write"];
const open = (enabled = true, visits = false) =>
  (openRowsWhenShown("Ver tudo"), renderSignedIn(
    <NuqsTestingAdapter hasMemory>
      <DealPage id={openDeal.id} property={slots} />
      <Toaster />
    </NuqsTestingAdapter>,
    permissions,
    "individual",
    enabled,
    false,
    false,
    visits,
  ));
const press = async (name: string | RegExp) => userEvent.click(await screen.findByRole("button", { name }));
const section = (name: string) => screen.findByRole("region", { name });

afterEach(() => {
  toast.dismiss();
});

beforeEach(() => {
  vi.stubGlobal("requestAnimationFrame", (callback: () => void) => setTimeout(callback));
  serveMembers([member("membro-ana", "Ana Exemplo", true)]);
  deal = { ...openDeal, parties: openDeal.parties.slice(0, 1) };
  changes = [];
  owners = [rui];
  found = flat;
  serveDeal(() => deal);
  server.use(
    http.get("*/api/properties/:id/owners", () =>
      HttpResponse.json({
        data: {
          property_version: 1,
          owners: owners.map((owner) => ({ ...owner, whatsapp: "+5562999990000", is_removed: false })),
        },
      }),
    ),
    http.patch("*/api/deals/:id", async ({ request }) => {
      const body = (await request.json()) as Record<string, unknown>;
      changes.push(body);
      deal = { ...deal, version: deal.version + 1 };
      if (body.parties) {
        const entered = body.parties as { contact_id: string; role: "buyer" | "seller" }[];
        deal.parties = entered.map((party) => ({
          name: party.contact_id === rui.contact_id ? rui.name : bia.name,
          whatsapp: "+5562999990000",
          is_main: party.role === "buyer",
          ...party,
        }));
      }
      if ("property_id" in body) deal.linked_property = body.property_id ? linked : null;
      return HttpResponse.json({ data: { id: deal.id, version: deal.version, stage_id: deal.stage_id } });
    }),
  );
});

describe("linking", () => {
  const choose = async () => {
    await press("Ligar a um imóvel");
    await press(flat.title);
  };

  it("says what changes, links with the owner who was ticked, and lands on the section", async () => {
    open();
    await choose();
    expect(await screen.findByRole("heading", { name: "O que muda no negócio" })).toHaveFocus();
    const dialog = screen.getByRole("dialog", { name: "Ligar a um imóvel" });
    expect(dialog).toHaveTextContent("“Apartamento Exemplo” → para “Apartamento de 3 quartos, Setor Bueno”");
    expect(dialog).toHaveTextContent("Uso: de Residencial → para Comercial");
    expect(dialog).not.toHaveTextContent("Tipo:");
    expect(dialog).toHaveTextContent("O valor do negócio continua R$ 350.000,00. O imóvel está por R$ 650.000,00.");
    const owner = await within(dialog).findByRole("checkbox", { name: rui.name });
    expect(owner).not.toBeChecked();
    await userEvent.click(owner);
    await press("Ligar imóvel");
    expect(await screen.findByText("Imóvel ligado ao negócio.")).toBeInTheDocument();
    expect(changes).toEqual([
      { version: 4, property_id: flat.id, parties: [buyer, { contact_id: rui.contact_id, role: "seller" }] },
    ]);
    await waitFor(() => expect(screen.getByRole("heading", { name: "Imóvel e valores" })).toHaveFocus());
    expect(screen.getByRole("link", { name: flat.code })).toBeInTheDocument();
  });

  it("fills an empty value, and leaves the participants alone when nobody was ticked", async () => {
    deal = { ...deal, value_cents: null };
    open();
    await choose();
    expect(await screen.findByText("Valor: R$ 650.000,00")).toBeInTheDocument();
    await press("Ligar imóvel");
    await waitFor(() => expect(changes).toEqual([{ version: 4, property_id: flat.id }]));
  });

  const stays = (name: string) => `${name} continua como vendedor neste negócio. Se não for mais, tire em Participantes.`;

  it.each([
    ["seller" as const, true],
    ["buyer" as const, false],
  ])("on a change, says that the owner of the property before stays as %s: %s", async (role, said) => {
    const before = { ...linked, id: "antes", code: "IM-0007", lacks_owner_in_deal: false };
    const person = { whatsapp: "+5562999990000", is_main: false };
    deal = { ...deal, linked_property: before, parties: [...deal.parties, { ...rui, ...person, role }, { ...caio, ...person, role: "seller" }] };
    server.use(
      http.get("*/api/properties/:id/owners", ({ params }) => {
        const owner = params.id === "antes" ? rui : bia;
        return HttpResponse.json({ data: { property_version: 1, owners: [{ ...owner, whatsapp: null, is_removed: false }] } });
      }),
    );
    open();
    await press("Trocar o imóvel ligado");
    await press(flat.title);
    await screen.findByText(`${bia.name} já participa`);
    if (said) expect(await screen.findByText(stays(rui.name))).toBeInTheDocument();
    else expect(screen.queryByText(stays(rui.name))).not.toBeInTheDocument();
    expect(screen.queryByText(stays(caio.name))).not.toBeInTheDocument();
  });

  it("on a change, says nothing of who owns both properties", async () => {
    const before = { ...linked, id: "antes", code: "IM-0007", lacks_owner_in_deal: false };
    const sells = { whatsapp: "+5562999990000", is_main: false, role: "seller" as const };
    deal = { ...deal, linked_property: before, parties: [...deal.parties, { ...rui, ...sells }, { ...caio, ...sells }] };
    server.use(
      http.get("*/api/properties/:id/owners", async ({ params }) => {
        if (params.id !== "antes") await delay(50);
        const people = params.id === "antes" ? [rui, caio] : [rui];
        const data = { property_version: 1, owners: people.map((owner) => ({ ...owner, whatsapp: null, is_removed: false })) };
        return HttpResponse.json({ data });
      }),
    );
    open();
    await press("Trocar o imóvel ligado");
    await press(flat.title);
    const seen = vi.fn();
    const observer = new MutationObserver(() => {
      if (screen.queryByText(stays(rui.name))) seen();
    });
    observer.observe(document.body, { childList: true, subtree: true });
    expect(await screen.findByText(stays(caio.name))).toBeInTheDocument();
    observer.disconnect();
    expect(screen.queryByText(stays(rui.name))).not.toBeInTheDocument();
    expect(seen).not.toHaveBeenCalled();
  });

  it("has no checkbox for an owner who is already there", async () => {
    owners = [bia];
    open();
    await choose();
    expect(await screen.findByText(`${bia.name} já participa`)).toBeInTheDocument();
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
  });

  it("sends to the captor who does not see the owners, of the property chosen nor of the one before", async () => {
    const asked = vi.fn();
    server.use(
      http.get("*/api/properties/:id/owners", () => {
        asked();
        return refuse(404, "not_found", null, "Não encontrado");
      }),
    );
    found = { ...flat, listing: { sees_everything: false } };
    deal = { ...deal, linked_property: { ...linked, id: "antes", code: "IM-0007", lacks_owner_in_deal: null } };
    open();
    await press("Trocar o imóvel ligado");
    await press(flat.title);
    const dialog = await screen.findByRole("dialog", { name: "Ligar a um imóvel" });
    expect(dialog).toHaveTextContent("Confira com quem capta o imóvel se o proprietário precisa entrar neste negócio.");
    expect(asked).not.toHaveBeenCalled();
    await press("Ligar imóvel");
    await waitFor(() => expect(changes).toEqual([{ version: 4, property_id: flat.id }]));
  });

  it.each([
    ["who is not in the deal", "membro-caio", true],
    ["who is an assignee of it", "membro-ana", false],
    ["who sees every deal", null, false],
  ])("before linking, says what the captor will read: %s", async (_, following_captor_id, said) => {
    const listing = { sees_everything: false, is_captor: false, captor: { name: "Caio Captador" }, following_captor_id };
    found = { ...flat, listing };
    open();
    await choose();
    const dialog = await screen.findByRole("dialog", { name: "Ligar a um imóvel" });
    await within(dialog).findByRole("heading", { name: "O que muda no negócio" });
    const text =
      "Caio Captador vai acompanhar este negócio: vê a etapa, a data, o primeiro nome do comprador e a inicial do sobrenome. Não vê contato, valor nem anotações.";
    if (said) expect(dialog).toHaveTextContent(text);
    else expect(dialog).not.toHaveTextContent("vai acompanhar");
  });

  it("asks for a property, and goes back to the search with the refusal", async () => {
    const message = "Este imóvel não está mais cadastrado.";
    server.use(http.patch("*/api/deals/:id", () => refuse(422, "validation", "property_id", message)));
    open();
    await press("Ligar a um imóvel");
    await press("Ligar imóvel");
    expect(await screen.findByText("Escolha um imóvel.")).toBeInTheDocument();
    await press(flat.title);
    await press("Ligar imóvel");
    expect(await screen.findByText(message)).toBeInTheDocument();
    await waitFor(() => expect(screen.getByLabelText(/^Buscar imóvel/)).toHaveFocus());
  });

  it("gives the search back with another choice", async () => {
    open();
    await choose();
    await press("Escolher outro");
    await waitFor(() => expect(screen.getByLabelText(/^Buscar imóvel/)).toHaveFocus());
  });
});

describe("an interest that came from the site after the property changed", () => {
  const code = "IM-0042";
  beforeEach(() => {
    deal = { ...deal, leads: [{ ...lead, property_of_interest: `${code} (o anúncio já tinha mudado)` }] };
  });

  it("has the code as a link", async () => {
    open();
    expect(await screen.findByRole("link", { name: code })).toHaveAttribute("href", `/imoveis?busca=${code}`);
  });

  it("is only text to who does not open properties", async () => {
    renderSignedIn(
      <NuqsTestingAdapter hasMemory>
        <DealPage id={deal.id} />
      </NuqsTestingAdapter>,
      ["customer:read"],
    );
    expect(await screen.findByText(`${code} (o anúncio já tinha mudado)`)).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: code })).not.toBeInTheDocument();
  });
});

describe("linking from the interest", () => {
  const first = { ...lead, property_of_interest: "Casa no Jardim Inventado" };
  const last = { ...lead, id: "interesse-2", property_of_interest: "Apartamento 3 quartos", received_at: "2026-12-02T15:00:00Z" };
  const fromLast = "Ligar imóvel do interesse recebido em 02/12/2026 12:00";
  beforeEach(() => {
    deal = { ...deal, leads: [first, last, { ...lead, id: "interesse-3" }] };
  });

  it("opens the search with the text of that interest, and lands on the property once it is linked", async () => {
    open();
    expect(await screen.findAllByRole("button", { name: /^Ligar imóvel do interesse/ })).toHaveLength(2);
    await press(fromLast);
    const dialog = await screen.findByRole("dialog", { name: "Ligar a um imóvel" });
    expect(within(dialog).getByLabelText(/^Buscar imóvel/)).toHaveValue("Apartamento 3 quartos");
    await press("Ligar imóvel");
    expect(await screen.findByText("Escolha um imóvel.")).toBeInTheDocument();
    expect(changes).toEqual([]);
    await press(flat.title);
    await press("Ligar imóvel");
    expect(await screen.findByText("Imóvel ligado ao negócio.")).toBeInTheDocument();
    expect(changes).toEqual([{ version: 4, property_id: flat.id }]);
    await waitFor(() => expect(screen.getByRole("heading", { name: "Imóvel e valores" })).toHaveFocus());
    expect(screen.queryByRole("button", { name: /^Ligar imóvel/ })).not.toBeInTheDocument();
  });

  it("gives the focus back when it is closed, and the other way in stays empty", async () => {
    open();
    await press(fromLast);
    await press("Cancelar");
    await waitFor(() => expect(screen.getByRole("button", { name: fromLast })).toHaveFocus());
    expect(changes).toEqual([]);
    await press("Ligar a um imóvel");
    expect(await screen.findByLabelText(/^Buscar imóvel/)).toHaveValue("");
  });

  it.each<[string, Partial<Schemas["DealDto"]>, boolean]>([
    ["with a property linked", { linked_property: linked }, true],
    ["with a property that the person does not see any more", { is_link_unavailable: true }, true],
    [
      "with a development linked",
      { linked_development: { id: "obra", name: "Obra Inventada", developer_name: "Construtora Exemplo", is_removed: false } },
      true,
    ],
    ["in a closed deal", { closed_on: "2026-12-20", missing: null }, true],
    ["with properties turned off", {}, false],
  ])("is not offered %s", async (_, change, enabled) => {
    deal = { ...deal, ...change };
    open(enabled);
    expect(await section("Dados do interesse")).toHaveTextContent("Apartamento 3 quartos");
    expect(screen.queryByRole("button", { name: /^Ligar imóvel/ })).not.toBeInTheDocument();
  });
});

describe("a linked property", () => {
  beforeEach(() => {
    deal = { ...deal, linked_property: linked };
  });

  it("is taken away after a question, and keeps the text", async () => {
    open();
    expect(await section("Imóvel e valores")).toHaveTextContent(
      "Estes dados são do negócio. Mudar o imóvel depois não muda aqui.",
    );
    await press("Desligar o imóvel");
    const dialog = await screen.findByRole("alertdialog", { name: "Desligar este imóvel?" });
    expect(dialog).toHaveTextContent("O título e os valores continuam no negócio.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Desligar" }));
    expect(await screen.findByText("Imóvel desligado.")).toBeInTheDocument();
    expect(changes).toEqual([{ version: 4, property_id: null }]);
    expect(await screen.findByRole("button", { name: "Ligar a um imóvel" })).toBeInTheDocument();
  });

  it("lands on the title although the question gives the focus back to the button that goes away", async () => {
    open();
    await press("Desligar o imóvel");
    const button = document.querySelector<HTMLElement>("[data-slot=alert-dialog-trigger][aria-expanded=true]")!;
    const { promise: held, resolve: release } = Promise.withResolvers<void>();
    const readAgain = vi.fn();
    server.use(
      http.get("*/api/deals/:id", async () => {
        readAgain();
        await held;
        return HttpResponse.json({ data: deal });
      }),
    );
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Desligar" }));
    await waitFor(() => expect(readAgain).toHaveBeenCalled());
    await waitFor(() => expect(button).toHaveFocus());
    const title = screen.getByRole("heading", { name: "Imóvel e valores" });
    title.addEventListener("focus", () => button.focus(), { once: true });
    release();
    expect(await screen.findByRole("button", { name: "Ligar a um imóvel" })).toBeInTheDocument();
    await waitFor(() => expect(title).toHaveFocus());
  });

  it("leaves the focus alone when it goes away after a refusal", async () => {
    server.use(http.patch("*/api/deals/:id", () => refuse(500)));
    const { client } = open();
    await press("Desligar o imóvel");
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Desligar" }));
    await waitFor(() => expect(document.querySelector("[data-sonner-toast]")).toBeInTheDocument());
    await userEvent.click(document.body);
    deal = { ...deal, version: 9, linked_property: null };
    await act(() => client.invalidateQueries({ queryKey: ["customers", "deal"] }));
    expect(await screen.findByRole("button", { name: "Ligar a um imóvel" })).toBeInTheDocument();
    expect(document.body).toHaveFocus();
  });

  it.each(["Caio Captador", null, undefined])("says who may follow the stage: %s", async (captor_follows) => {
    const followed = { ...linked, captor_follows };
    deal = { ...deal, linked_property: followed };
    open();
    const region = await section("Imóvel e valores");
    if (captor_follows) expect(region).toHaveTextContent("Caio Captador pode acompanhar a etapa deste negócio.");
    else expect(region).not.toHaveTextContent("acompanhar");
  });

  it("says that it was removed, without a link to it", async () => {
    deal = { ...deal, linked_property: { ...linked, is_removed: true } };
    open();
    expect(await screen.findByText("O imóvel ligado foi removido.")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: flat.code })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Trocar o imóvel ligado" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Incluir proprietário" })).not.toBeInTheDocument();
  });

  describe("of an agency, to a property that the person does not see any more", () => {
    const unavailable = "O imóvel ligado não está mais disponível para você. Os dados do negócio continuam.";
    const mayFollow = "Enquanto o link existir, quem capta o imóvel pode acompanhar a etapa deste negócio.";
    beforeEach(() => {
      deal = { ...deal, linked_property: null, is_link_unavailable: true };
    });

    it("warns on the closed row", async () => {
      open();
      await screen.findByText(unavailable);
      await userEvent.click(screen.getByRole("button", { name: "Fechar tudo" }));
      expect(screen.getByRole("button", { name: /^Imóvel e valores/ })).toHaveAccessibleName(/não está mais disponível para você/);
    });

    it("says only that, and takes the link away", async () => {
      server.use(
        http.patch("*/api/deals/:id", async ({ request }) => {
          changes.push((await request.json()) as Record<string, unknown>);
          deal = { ...deal, version: 5, is_link_unavailable: false };
          return HttpResponse.json({ data: { id: deal.id, version: 5, stage_id: deal.stage_id } });
        }),
      );
      open();
      expect(await screen.findByText(unavailable)).toBeInTheDocument();
      expect(screen.getByText(mayFollow)).toBeInTheDocument();
      expect(screen.queryByText("Imóvel cadastrado")).not.toBeInTheDocument();
      expect(screen.queryByRole("button", { name: "Ligar a um imóvel" })).not.toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Trocar o imóvel ligado" })).toBeInTheDocument();
      await press("Desligar o imóvel");
      await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Desligar" }));
      expect(await screen.findByText("Imóvel desligado.")).toBeInTheDocument();
      expect(changes).toEqual([{ version: 4, property_id: null }]);
      expect(await screen.findByRole("button", { name: "Ligar a um imóvel" })).toBeInTheDocument();
      expect(screen.queryByText(unavailable)).not.toBeInTheDocument();
      expect(screen.queryByText(mayFollow)).not.toBeInTheDocument();
      await waitFor(() => expect(screen.getByRole("heading", { name: "Imóvel e valores" })).toHaveFocus());
    });

    it("stays said in a closed deal, without a button", async () => {
      deal = { ...deal, closed_on: "2026-12-20", missing: null };
      open();
      expect(await screen.findByText(unavailable)).toBeInTheDocument();
      expect(screen.getByText(mayFollow)).toBeInTheDocument();
      expect(screen.queryByRole("button", { name: /Trocar|Desligar|Ligar a|Incluir/ })).not.toBeInTheDocument();
    });
  });

  it("stays in a closed deal, without a button", async () => {
    deal = { ...deal, closed_on: "2026-12-20", missing: null };
    open();
    expect(await screen.findByRole("link", { name: flat.code })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Trocar|Desligar|Ligar a|Incluir/ })).not.toBeInTheDocument();
  });

  it("offers its owner among the participants while there is no seller", async () => {
    open();
    await press("Incluir proprietário");
    await press("Incluir");
    expect(await screen.findByText("Escolha quem incluir.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("checkbox", { name: rui.name }));
    await press("Incluir");
    expect(await screen.findByText("Proprietário incluído no negócio.")).toBeInTheDocument();
    expect(changes).toEqual([{ version: 4, parties: [buyer, { contact_id: rui.contact_id, role: "seller" }] }]);
  });

  it("lands on the owner who entered, and not on the same person in a page left behind", async () => {
    const left = document.createElement("div");
    left.innerHTML = `<p id="participante-${rui.contact_id}" tabindex="-1"></p>`;
    document.body.prepend(left);
    HTMLElement.prototype.checkVisibility = function () {
      return !left.contains(this);
    };
    try {
      open();
      await press("Incluir proprietário");
      await userEvent.click(await screen.findByRole("checkbox", { name: rui.name }));
      await press("Incluir");
      const row = await waitFor(() => {
        const found = within(screen.getByRole("region", { name: "Participantes" })).getByText(rui.name).closest("li");
        expect(found).toHaveFocus();
        return found;
      });
      expect(left.contains(row)).toBe(false);
    } finally {
      left.remove();
      Reflect.deleteProperty(HTMLElement.prototype, "checkVisibility");
    }
  });

  it("says who may include it when every owner is a customer of somebody else", async () => {
    owners = [{ contact_id: null, name: "Lia Inventada" }];
    open();
    const parties = within(await section("Participantes"));
    expect(await parties.findByText(toAsk)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Incluir proprietário" })).not.toBeInTheDocument();
  });

  it("says that the owner was removed from the customers, and asks nobody for it", async () => {
    server.use(
      http.get("*/api/properties/:id/owners", () =>
        HttpResponse.json({ data: { property_version: 1, owners: [{ ...rui, whatsapp: null, is_removed: true }] } }),
      ),
    );
    open();
    const parties = within(await section("Participantes"));
    const text = "O proprietário do imóvel não está neste negócio. O cadastro do proprietário foi removido de Clientes.";
    expect(await parties.findByText(text)).toBeInTheDocument();
    expect(screen.queryByText(/Peça ao titular/)).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Incluir proprietário" })).not.toBeInTheDocument();
  });

  it("says it in the sheet when the owners were only read there", async () => {
    owners = [{ contact_id: null, name: "Lia Inventada" }];
    server.use(http.get("*/api/properties/:id/owners", () => HttpResponse.json({}, { status: 500 })));
    open();
    await press("Incluir proprietário");
    const sheet = within(await screen.findByRole("dialog"));
    const retry = await sheet.findByRole("button", { name: "Tentar novamente" });
    server.use(
      http.get("*/api/properties/:id/owners", () =>
        HttpResponse.json({ data: { property_version: 1, owners: [{ ...owners[0], whatsapp: null, is_removed: false }] } }),
      ),
    );
    await userEvent.click(retry);
    expect(await sheet.findByText(toAsk)).toBeInTheDocument();
    expect(sheet.queryByRole("button", { name: "Incluir" })).not.toBeInTheDocument();
  });

  it("does not offer the owner when somebody already sells", async () => {
    deal = { ...deal, parties: [...deal.parties, { ...caio, role: "seller", whatsapp: "+5562999990000", is_main: false }] };
    open();
    await section("Participantes");
    expect(screen.queryByRole("button", { name: "Incluir proprietário" })).not.toBeInTheDocument();
  });
});

it("shows nothing of it with properties turned off", async () => {
  open(false);
  await section("Imóvel e valores");
  expect(screen.queryByRole("button", { name: "Ligar a um imóvel" })).not.toBeInTheDocument();
});

describe("a visit of the deal", () => {
  const schedule = async () => {
    open(true, true);
    await press("Marcar visita");
    return screen.findByLabelText<HTMLInputElement>("Imóvel ou lugar");
  };

  it("starts with the property, with a title that fits", async () => {
    deal = { ...deal, property_title: "ã".repeat(200), linked_property: linked };
    expect(await schedule()).toHaveValue("ã".repeat(191));
    expect(screen.getByText("Imóvel cadastrado: IM-0042")).toBeInTheDocument();
  });

  it("does not take the link of a property that is leaving with its broker", async () => {
    deal = { ...deal, linked_property: { ...linked, is_leaving: true } };
    expect(await schedule()).toHaveValue("Apartamento Exemplo");
    expect(screen.queryByText("Imóvel cadastrado: IM-0042")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Escolher um imóvel cadastrado" })).toBeInTheDocument();
  });
});
