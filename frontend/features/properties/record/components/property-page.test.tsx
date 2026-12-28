import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { leavesWithAccess, sayDoubt } from "@/components/shared/lasting-notice";
import { Toaster } from "@/components/ui/sonner";
import type { components } from "@/lib/api/schema";
import { currentUserKey } from "@/lib/session";
import { hidePage, PageLeftBehind } from "@/test/page-left-behind";
import { server } from "@/test/server";
import { overviewKey, propertyKey, type Property, type PropertyListing } from "../../shared/api/use-properties";
import { PropertiesWatch } from "../../shared/components/properties-watch";
import { broker, flat, flatOverview, list, openRow, refuse, renderSignedIn, servePlaces, teamListing } from "../../shared/test-support";
import type { DealSlots } from "./deal-slots";
import { PropertyPage, type ExtraSection } from "./property-page";

const { replace } = vi.hoisted(() => ({ replace: vi.fn() }));
vi.mock("next/navigation", () => ({ useRouter: () => ({ replace, back: vi.fn(), push: vi.fn() }) }));

let saved: Property;
let sent: { method: string; path: string; body: Record<string, unknown> }[];

const at = `*/api/properties/${flat.id}`;
const others = (name: string) => screen.queryByRole("heading", { level: 2, name });

function open(property: Partial<Property> = {}, permissions = broker, extra?: ExtraSection[]) {
  saved = { ...flat, ...property };
  return renderSignedIn(
    <>
      <PageLeftBehind>
        <PropertyPage id={flat.id} extra={extra} Send={Send} />
      </PageLeftBehind>
      <Toaster />
    </>,
    permissions,
  );
}

const Send = ({ property }: { property: Property }) => <button>Enviar {property.code}</button>;
const sendName = `Enviar ${flat.code}`;

const photo: components["schemas"]["PropertyPhotoDto"] = {
  id: "foto-1",
  is_cover: true,
  status: "ready",
  caption: null,
  created_at: flat.created_at,
  versions: [],
};
const notFound = () => refuse(404, "Não encontrado", null, "not_found");
const section = async (name: string) => openRow(await screen.findByRole("region", { name }));

async function edit(name: string) {
  await userEvent.click(within(await section(name)).getByRole("button", { name: `Editar ${name}` }));
  return screen.findByRole("dialog", { name: `Editar ${name}` });
}
const save = (dialog: HTMLElement, name = "Salvar") => userEvent.click(within(dialog).getByRole("button", { name }));

async function retype(field: HTMLElement, text: string) {
  await userEvent.clear(field);
  if (text) await userEvent.type(field, text);
}

afterEach(() => {
  toast.dismiss();
});

beforeEach(() => {
  replace.mockReset();
  sent = [];
  servePlaces();
  server.use(
    http.get(at, () => HttpResponse.json({ data: saved })),
    http.get(`${at}/photos`, () => HttpResponse.json({ data: [photo], meta: { version: 1 } })),
    http.get(`${at}/rentals/situation`, () => HttpResponse.json({ data: { is_rented: false } })),
    http.get(`${at}/history`, () => list([{ kind: "registered", changed_at: flat.created_at, changed_by: { name: "Ana Exemplo" } }])),
    http.patch(at, async ({ request }) => {
      const body = (await request.json()) as Record<string, unknown>;
      sent.push({ method: "PATCH", path: "", body });
      const change = Object.fromEntries(Object.entries(body).filter(([name]) => name !== "accepts_loss"));
      saved = { ...saved, ...change, title: flat.title, version: saved.version + 1 } as Property;
      return HttpResponse.json({ data: saved });
    }),
    http.put(`${at}/status`, async ({ request }) => {
      const body = (await request.json()) as { status: Property["status"] };
      sent.push({ method: "PUT", path: "status", body });
      saved = { ...saved, status: body.status, version: saved.version + 1 };
      return HttpResponse.json({ data: saved });
    }),
    http.post("*/api/properties/matches", async ({ request }) => {
      sent.push({ method: "POST", path: "matches", body: (await request.json()) as Record<string, unknown> });
      return HttpResponse.json({ data: [] });
    }),
  );
});

describe("record", () => {
  it("shows every section of this part, and nothing of the next ones", async () => {
    open();
    expect(await screen.findByRole("heading", { level: 1, name: flat.title })).toBeInTheDocument();
    expect(screen.getAllByRole("heading", { level: 2 }).map((heading) => heading.textContent)).toEqual([
      "Fotos",
      "Preços",
      "Características",
      "Localização",
      "Descrição",
      "Finalidade e título",
      "Anotações internas",
      "Histórico",
      "Remover imóvel",
    ]);
    expect(screen.getByText("Venda · Apartamento · Setor Bueno, Goiânia")).toBeInTheDocument();
    expect(within(await section("Características")).getByText("Térreo")).toBeInTheDocument();
    expect(within(await section("Localização")).getByText("74000-000")).toBeInTheDocument();
    expect(screen.queryByText(/negócio|proprietário|matrícula|em breve/i)).not.toBeInTheDocument();
  });

  it.each<[string, Partial<Property>, number]>([
    ["without a price", { sale_price_cents: null }, 1],
    ["reserved", { status: "reserved" }, 0],
    ["sold", { status: "sold" }, 0],
    ["rented", { status: "rented", purpose: "rent" }, 0],
    ["off the market", { status: "off_market" }, 0],
    ["whose data was erased", { anonymized_at: "2026-12-20T15:00:00Z" }, 0],
  ])("offers to send only what is available: %s", async (_, change, links) => {
    open(change);
    expect(await screen.findByRole("heading", { level: 1, name: flat.title })).toBeInTheDocument();
    expect(screen.queryAllByRole("button", { name: sendName })).toHaveLength(links);
  });

  it("only reads without property:write", async () => {
    open({ missing: ["price"], can_manage: false, private_notes: undefined }, ["property:read"]);
    await section("Preços");
    expect(screen.queryByRole("button", { name: /Editar|Mudar situação|Remover/ })).not.toBeInTheDocument();
    for (const hidden of ["Anotações internas", "Falta preencher", "Remover imóvel"]) expect(others(hidden)).toBeNull();
  });

  it("says that it is gone, or offers to try again", async () => {
    server.use(http.get(at, notFound));
    const { unmount } = open();
    expect(await screen.findByRole("heading", { level: 1, name: "Não encontramos este imóvel" })).toBeInTheDocument();
    expect(screen.getByText("Ele pode ter sido removido.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver imóveis" })).toHaveAttribute("href", "/imoveis");
    unmount();
    server.use(http.get(at, () => refuse(400)));
    open();
    expect(await screen.findByText("Não foi possível carregar este imóvel.")).toBeInTheDocument();
    server.use(http.get(at, () => HttpResponse.json({ data: saved })));
    await userEvent.click(screen.getByRole("button", { name: "Tentar novamente" }));
    expect(await section("Preços")).toBeInTheDocument();
  });

  it("takes the sections that the page gives, in their groups and by permission", async () => {
    const Content = ({ id, title, property }: React.ComponentProps<ExtraSection["Content"]>) => (
      <section aria-labelledby={id}>
        <h2 id={id}>{title}</h2>
        {property.code}
      </section>
    );
    open({}, [...broker, "customer:read"], [
      { id: "a", title: "Pessoas", group: "people", permission: "customer:read", Content },
      { id: "b", title: "Papel", group: "papers", Content },
      { id: "c", title: "Restrita", group: "papers", permission: "customer:document", Content },
    ]);
    const titlesOf = async (name: string) =>
      within(await screen.findByRole("group", { name })).getAllByRole("heading", { level: 2 }).map((heading) => heading.textContent);
    expect(await titlesOf("Pessoas e negócios")).toEqual(["Pessoas"]);
    expect(await titlesOf("Documentos e registro")).toEqual(["Papel", "Anotações internas", "Histórico"]);
  });

  it("starts with every row closed, saying what it has, and opens them all at once", async () => {
    open();
    const rows = () => screen.getAllByRole("button").filter((button) => button.matches("[aria-expanded][aria-labelledby]"));
    const prices = await screen.findByRole("button", { name: /^Preços R\$/, expanded: false });
    expect(screen.queryByRole("button", { name: "Editar Preços" })).not.toBeInTheDocument();
    expect(await screen.findByRole("button", { name: "Fotos 1 foto" })).toBeInTheDocument();
    await userEvent.click(prices);
    expect(screen.getByRole("button", { name: "Editar Preços" })).toBeVisible();
    expect(prices).toHaveAccessibleName("Preços");
    await userEvent.click(screen.getByRole("button", { name: "Abrir tudo" }));
    expect(rows()).toHaveLength(8);
    for (const row of rows()) expect(row).toHaveAttribute("aria-expanded", "true");
    await userEvent.click(screen.getByRole("button", { name: "Fechar tudo" }));
    for (const row of rows()) expect(row).toHaveAttribute("aria-expanded", "false");
  });

  it("opens the block that the address names", async () => {
    window.location.hash = "#localizacao";
    open();
    expect(await screen.findByRole("button", { name: "Editar Localização" })).toBeVisible();
    expect(screen.getByRole("heading", { level: 2, name: "Localização" })).toHaveFocus();
    window.location.hash = "";
  });

  it("says in the closed row what must not be missed", async () => {
    server.use(
      http.get(`${at}/history`, () => refuse(400)),
      http.get(`${at}/photos`, () => HttpResponse.json({ data: [photo, { ...photo, id: "foto-2", status: "failed" }], meta: { version: 1 } })),
    );
    open();
    expect(await screen.findByRole("button", { name: "Histórico Não carregou" })).toBeInTheDocument();
    expect(await screen.findByRole("button", { name: "Fotos 1 de 2 fotos com problema" })).toBeInTheDocument();
  });

  it("shows the first photos at the top, which lead to all of them", async () => {
    server.use(
      http.get(`${at}/photos`, () =>
        HttpResponse.json({ data: [{ ...photo, versions: [{ width: 640, height: 480, url: "https://fotos.test/1" }] }], meta: { version: 1 } }),
      ),
    );
    open();
    await userEvent.click(await screen.findByRole("button", { name: "Ver 1 foto" }));
    expect(screen.getByRole("button", { name: "Adicionar fotos" })).toBeVisible();
  });
});

describe("in an agency", () => {
  const captor: PropertyListing = { ...teamListing, captor: { name: "Ana Exemplo" }, is_captor: true, sees_everything: true, can_edit: true };
  const captors = [...broker, "customer:document"];
  let listing: PropertyListing;
  let asked: string[];

  const openIn = (to: PropertyListing, permissions = captors, canRegister = false) => {
    listing = to;
    saved = { ...flat, listing: to };
    return renderSignedIn(
      <>
        <PropertyPage id={flat.id} Send={Send} />
        <Toaster />
      </>,
      permissions,
      true,
      false,
      "agency",
      canRegister,
    );
  };
  const titles = () => screen.getAllByRole("heading", { level: 2 }).map((heading) => heading.textContent);
  const answerAll = () => {
    asked.push("record");
    return listing.sees_everything ? HttpResponse.json({ data: { ...saved, listing } }) : notFound();
  };

  beforeEach(() => {
    asked = [];
    server.use(
      http.get(at, answerAll),
      http.get(`${at}/overview`, () => {
        asked.push("overview");
        return HttpResponse.json({ data: { ...flatOverview, listing } });
      }),
    );
  });

  it("shows a colleague what the team reads, and who to talk to", async () => {
    openIn(teamListing);
    const location = await section("Localização");
    expect(location).toHaveTextContent(
      "O proprietário e o endereço exato ficam com o captador. Para saber ou marcar uma visita, fale com Caio Exemplo.",
    );
    expect(titles()).toEqual(["Captação", "Preços", "Características", "Localização", "Descrição"]);
    const listed = await section("Captação");
    expect(within(listed).getByText("Imobiliária")).toBeInTheDocument();
    expect(within(listed).getByText("Caio Exemplo")).toBeInTheDocument();
    expect(within(listed).queryByText("Quem vê")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Editar|Mudar situação|Remover|Criar/ })).not.toBeInTheDocument();
    expect(document.body).not.toHaveTextContent(flat.street!);
    expect(asked).toEqual(["overview"]);
  });

  it.each([
    ["for sale", "sale" as const, 1],
    ["only for rent", "rent" as const, 0],
  ])("gives a colleague the deals of a property %s", async (_, purpose, buttons) => {
    const deals: DealSlots = {
      Create: () => null,
      CreateOfTeam: ({ property }) => <button type="button">Criar negócio de {property.code}</button>,
      OfTeam: ({ id, title }) => <h2 id={id}>{title}</h2>,
      Counts: ({ children }) => children({ open: 0, closed: 0, total: 0 }),
    };
    server.use(http.get(`${at}/overview`, () => HttpResponse.json({ data: { ...flatOverview, purpose } })));
    renderSignedIn(<PropertyPage id={flat.id} deals={deals} />, [...broker, "customer:read"], true, false, "agency");
    expect(await screen.findByRole("heading", { level: 2, name: "Negócios" })).toBeInTheDocument();
    expect(titles().slice(0, 3)).toEqual(["Captação", "Negócios", "Preços"]);
    expect(screen.queryAllByRole("button", { name: `Criar negócio de ${flat.code}` })).toHaveLength(buttons);
  });

  it.each([
    ["the whole record", captor, 1],
    ["only the overview", teamListing, 0],
  ])("offers to send the property to who sees %s", async (_, to, links) => {
    openIn(to);
    await screen.findByRole("heading", { level: 1, name: flat.title });
    await waitFor(() => expect(asked).toContain("overview"));
    if (links) await screen.findByRole("button", { name: sendName });
    else await screen.findByText(flat.description!.split("\n")[0], { exact: false });
    expect(screen.queryAllByRole("button", { name: sendName })).toHaveLength(links);
  });

  it("sends a colleague to the titular when nobody is the captor", async () => {
    openIn({ ...teamListing, captor: null });
    expect(await section("Localização")).toHaveTextContent("fale com o titular ou um administrador.");
    expect(within(await section("Captação")).getByText("Ninguém")).toBeInTheDocument();
  });

  it("shows everything to the captor of their own, without a way to change it yet", async () => {
    openIn({ ...captor, belongs_to: "captor", can_edit: false });
    const listed = await section("Captação");
    await section("Anotações internas");
    expect(within(listed).getByText("Você, como captador")).toBeInTheDocument();
    expect(within(listed).getByText("Ana Exemplo (você)")).toBeInTheDocument();
    expect(within(listed).getByText("Você, o titular e os administradores")).toBeInTheDocument();
    expect(await section("Localização")).toHaveTextContent(
      "O endereço exato só aparece para o captador, o titular e os administradores.",
    );
    expect(titles()[0]).toBe("Captação");
    expect(others("Remover imóvel")).toBeNull();
    expect(screen.queryByRole("button", { name: /Editar|Mudar situação|Remover/ })).not.toBeInTheDocument();
  });

  it.each([
    ["who manages the account", { belongs_to: "captor" as const, is_captor: false }, [...captors, "property:manage"], true],
    ["the captor", { belongs_to: "captor" as const, is_captor: true }, [...captors, "property:manage"], false],
    ["who manages, in one of the agency", { is_captor: false }, [...captors, "property:manage"], false],
    ["who does not manage", { belongs_to: "captor" as const, is_captor: false }, captors, false],
  ])("says that the captor is told of a change: %s", async (_, over, permissions, said) => {
    openIn({ ...captor, captor: { name: "Caio Exemplo" }, ...over }, permissions);
    const listed = await section("Captação");
    await section("Anotações internas");
    const text = "Caio Exemplo recebe um aviso quando outra pessoa muda este imóvel.";
    if (said) expect(listed).toHaveTextContent(text);
    else expect(listed).not.toHaveTextContent("recebe um aviso");
  });

  it("offers the changes when the API takes them", async () => {
    openIn(captor, captors, true);
    expect(within(await section("Preços")).getByRole("button", { name: "Editar Preços" })).toBeInTheDocument();
    expect(others("Remover imóvel")).toBeInTheDocument();
  });

  it.each([
    ["the overview says so", overviewKey(flat.id)],
    ["the whole record is refused first", propertyKey(flat.id)],
  ])("takes away what only the captor reads when somebody else is the captor: %s", async (_, queryKey) => {
    const { client } = openIn(captor, captors, true);
    const dialog = await edit("Preços");
    await retype(within(dialog).getByLabelText("Preço de venda"), "1");
    const owners = ["customers", "property-owners", flat.id];
    client.setQueryData(owners, "read before");
    client.setQueryData(propertyKey("outro"), { ...saved, id: "outro" });
    listing = teamListing;
    await act(() => client.refetchQueries({ queryKey, exact: true }));
    await waitFor(() =>
      expect(screen.getByRole("region", { name: "Localização" })).toHaveTextContent("fale com Caio Exemplo."),
    );
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    const lost = "Você não é mais o captador deste imóvel. O que você digitou não foi salvo.";
    expect(await screen.findByText(lost)).toBeInTheDocument();
    expect(screen.queryByText("O que você digitou não foi salvo.")).not.toBeInTheDocument();
    const heading = screen.getByRole("heading", { level: 1, name: flat.title });
    await waitFor(() => expect(heading).toHaveFocus());
    expect(document.body).not.toHaveTextContent(flat.street!);
    await waitFor(() => expect(client.getQueryData(propertyKey(flat.id))).toBeUndefined());
    expect(client.getQueryData(owners)).toBeUndefined();
    expect(client.getQueryData(propertyKey("outro"))).toBeDefined();
  });

  it.each([
    ["the property is not found", () => server.use(http.get(at, notFound), http.get(`${at}/overview`, notFound))],
    ["somebody else is the captor", () => void (listing = teamListing)],
  ])("takes the notices with data away with the record when %s", async (_, refuseIt) => {
    const { client } = openIn(captor, captors, true);
    await section("Preços");
    act(() => {
      leavesWithAccess(sayDoubt("owner", "Não deu para confirmar se o proprietário Bia Inventada foi removido do imóvel."));
      sayDoubt("plain", "Não deu para confirmar se foi salvo.");
    });
    expect(await screen.findByText(/Bia Inventada foi removido/)).toBeInTheDocument();
    refuseIt();
    await act(() => client.refetchQueries({ queryKey: propertyKey(flat.id) }));
    await waitFor(() => expect(screen.queryByText(/Bia Inventada foi removido/)).not.toBeInTheDocument());
    expect(screen.getByText("Não deu para confirmar se foi salvo.")).toBeInTheDocument();
  });

  it("keeps the notices when a property that only the overview shows is opened", async () => {
    let answer = () => {};
    const held = new Promise<void>((resolve) => (answer = resolve));
    server.use(
      http.get(`${at}/overview`, async () => {
        await held;
        return HttpResponse.json({ data: { ...flatOverview, listing } });
      }),
    );
    openIn(teamListing, captors, true);
    act(() => void leavesWithAccess(sayDoubt("owner", "Não deu para confirmar se o proprietário Bia Inventada foi removido do imóvel.")));
    expect(await screen.findByText(/Bia Inventada foi removido/)).toBeInTheDocument();
    answer();
    expect(await screen.findByRole("heading", { level: 1, name: flat.title })).toBeInTheDocument();
    const leaves = waitFor(() => expect(screen.queryByText(/Bia Inventada foi removido/)).not.toBeInTheDocument());
    await expect(leaves).rejects.toThrow();
  });

  it("does not say it of a property that was removed, when the whole record is refused before the overview", async () => {
    const { client } = openIn(captor, captors, true);
    const dialog = await edit("Preços");
    await retype(within(dialog).getByLabelText("Preço de venda"), "1");
    let answerOverview = () => {};
    const held = new Promise<void>((resolve) => (answerOverview = resolve));
    server.use(
      http.get(at, notFound),
      http.get(`${at}/overview`, async () => {
        await held;
        return notFound();
      }),
    );
    await act(() => client.refetchQueries({ queryKey: propertyKey(flat.id), exact: true }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(screen.queryByText(/não foi salvo|captador deste imóvel/)).not.toBeInTheDocument();
    answerOverview();
    expect(await screen.findByRole("heading", { level: 1, name: "Não encontramos este imóvel" })).toBeInTheDocument();
    expect(
      screen.getByText("Ele pode ter sido removido, ter saído da imobiliária com o corretor que captou ou não estar mais disponível para você."),
    ).toBeInTheDocument();
    expect(await screen.findByText("O que você digitou não foi salvo.")).toBeInTheDocument();
    expect(screen.queryByText(/captador deste imóvel/)).not.toBeInTheDocument();
  });

  it("reads the overview again when removing is refused", async () => {
    openIn({ ...captor, is_captor: false }, captors, true);
    await userEvent.click(await screen.findByRole("button", { name: "Remover imóvel" }));
    server.use(
      http.delete(at, () => {
        listing = teamListing;
        return refuse(403);
      }),
    );
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Remover imóvel" }));
    await waitFor(() => expect(others("Anotações internas")).toBeNull());
    expect(await section("Captação")).toHaveTextContent("Caio Exemplo");
  });

  it("follows what the API says of this property, and not of the account", async () => {
    openIn({ ...captor, can_edit: false }, captors, true);
    await section("Anotações internas");
    expect(others("Remover imóvel")).toBeNull();
    expect(screen.queryByRole("button", { name: /Editar|Mudar situação|Enviar fotos/ })).not.toBeInTheDocument();
  });

  it.each(["contact-properties", "referred-properties"])("forgets the %s that list the one the person does not see any more", async (family) => {
    const { client } = openIn(captor);
    await section("Anotações internas");
    const of = (id: string) => ["customers", family, id];
    const page = (id: string) => ({ pages: [{ data: [{ id }], meta: { page: 1, per_page: 20, total: 1 } }], pageParams: [1] });
    client.setQueryData(of("bia"), page(flat.id));
    client.setQueryData(of("caio"), page("outro"));
    listing = teamListing;
    await act(() => client.refetchQueries({ queryKey: overviewKey(flat.id), exact: true }));
    await waitFor(() => expect(client.getQueryData(of("bia"))).toBeUndefined());
    expect(client.getQueryData(of("caio"))).toBeDefined();
  });

  it.each([
    ["lists it", flat.id, true],
    ["lists only others", "outro", false],
  ])("forgets the deals followed on Início and the notices once somebody else is the captor, when it %s", async (_, property_id, isForgotten) => {
    const { client } = openIn(captor);
    await section("Anotações internas");
    const followed = ["properties", "followed-deals"];
    client.setQueryData(followed, [{ property_id, customer_name: "Rui I." }]);
    const told = ["customers", "owner-notices", "list", 1];
    client.setQueryData(told, { data: [{ property: { property_id, title: flat.title } }], meta: { page: 1, per_page: 20, total: 1 } });
    listing = teamListing;
    await act(() => client.refetchQueries({ queryKey: overviewKey(flat.id), exact: true }));
    await waitFor(() => expect(others("Remover imóvel")).toBeNull());
    await waitFor(() => expect(client.getQueryData(followed) === undefined).toBe(isForgotten));
    expect(client.getQueryData(told) === undefined).toBe(isForgotten);
  });

  it("links the ones that may be the same, also after a change that does not speak of them", async () => {
    const other = { id: "outro", code: "IM-0017", title: "Apartamento igual", district: "Setor Bueno" };
    openIn(captor, captors, true);
    let reads = 0;
    server.use(
      // Only the first reading: the next one waits, as the page does after saving.
      http.get(at, () =>
        reads++ ? new Promise<never>(() => {}) : HttpResponse.json({ data: { ...saved, may_be_repeated_of: [other] } }),
      ),
    );
    const link = await screen.findByRole("link", { name: "IM-0017: Apartamento igual" });
    expect(link).toHaveAttribute("href", "/imoveis/outro");
    const dialog = await edit("Preços");
    await retype(within(dialog).getByLabelText("Preço de venda"), "1");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(screen.getByRole("link", { name: "IM-0017: Apartamento igual" })).toBeInTheDocument();
  });

  it("says it also when saving is what finds out", async () => {
    server.use(
      http.patch(at, () => {
        listing = teamListing;
        return refuse(403);
      }),
    );
    openIn(captor, captors, true);
    const dialog = await edit("Preços");
    await retype(within(dialog).getByLabelText("Preço de venda"), "1");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    expect(
      await screen.findByText("Você não é mais o captador deste imóvel. O que você digitou não foi salvo."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("shows what was saved after all once the sheet whose answer was lost goes away", async () => {
    openIn(captor);
    server.use(
      http.patch(at, () => {
        saved = { ...saved, sale_price_cents: 98_765_400, version: saved.version + 1 };
        return HttpResponse.error();
      }),
    );
    const dialog = await edit("Preços");
    await retype(within(dialog).getByLabelText("Preço de venda"), "123456");
    await save(dialog);
    expect(await within(dialog).findByText(/^Não deu para confirmar se foi salvo\. Verifique sua conexão/)).toBeInTheDocument();
    expect(screen.queryAllByText(/987\.654,00/)).toHaveLength(0);
    await userEvent.keyboard("{Escape}");
    await userEvent.click(await screen.findByRole("button", { name: "Descartar" }));
    expect((await screen.findAllByText(/987\.654,00/)).length).toBeGreaterThan(0);
  });

  it("takes a price whose answer was lost as saved when the property has it", async () => {
    openIn(captor);
    server.use(
      http.patch(at, async ({ request }) => {
        const { version, ...sent } = (await request.json()) as { version: number };
        saved = { ...saved, ...sent, version: version + 1 };
        return HttpResponse.error();
      }),
    );
    const dialog = await edit("Preços");
    await retype(within(dialog).getByLabelText("Preço de venda"), "987654");
    await save(dialog);
    expect(await screen.findByText("Dados salvos.")).toBeInTheDocument();
    expect((await screen.findAllByText(/987\.654,00/)).length).toBeGreaterThan(0);
    expect(screen.queryByText(/^Não deu para confirmar/)).not.toBeInTheDocument();
  });

  it("leaves it to the form when the overview says it while the change is still being sent", async () => {
    let answer = () => {};
    const held = new Promise<void>((resolve) => (answer = resolve));
    server.use(
      http.patch(at, async () => {
        await held;
        return refuse(403, "Você não pode mudar isto.");
      }),
    );
    const { client } = openIn(captor, captors, true);
    const dialog = await edit("Preços");
    await retype(within(dialog).getByLabelText("Preço de venda"), "1");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    listing = teamListing;
    await act(() => client.refetchQueries({ queryKey: overviewKey(flat.id), exact: true }));
    expect(await screen.findByText("Você não é mais o captador deste imóvel.")).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    answer();
    expect(await screen.findByText("O envio de “Editar Preços” falhou.")).toBeInTheDocument();
    expect(screen.queryByText(/não foi salvo/)).not.toBeInTheDocument();
  });

  it.each([
    ["says only that to a captor who typed nothing", captor, true],
    ["says nothing about it to who was not the captor", { ...captor, is_captor: false }, false],
  ])("%s", async (_, before, isSaid) => {
    const { client } = openIn(before);
    await section("Anotações internas");
    listing = teamListing;
    await act(() => client.refetchQueries({ queryKey: overviewKey(flat.id), exact: true }));
    await waitFor(() => expect(others("Anotações internas")).toBeNull());
    await waitFor(() => expect(screen.getByRole("heading", { level: 1 })).toHaveFocus());
    expect(screen.queryAllByText("Você não é mais o captador deste imóvel.")).toHaveLength(isSaid ? 1 : 0);
  });

  it("closes the page when the person does not see the property any more", async () => {
    const { client } = openIn(captor);
    await section("Anotações internas");
    server.use(http.get(at, notFound), http.get(`${at}/overview`, notFound));
    await act(() => client.refetchQueries({ queryKey: overviewKey(flat.id), exact: true }));
    expect(await screen.findByRole("heading", { level: 1, name: "Não encontramos este imóvel" })).toBeInTheDocument();
    expect(screen.queryByRole("heading", { level: 2 })).not.toBeInTheDocument();
    for (const key of [propertyKey(flat.id), overviewKey(flat.id)]) expect(client.getQueryData(key)).toBeUndefined();
  });

  it("keeps what the team reads when the rest does not come", async () => {
    server.use(http.get(at, () => refuse(400)));
    openIn(captor);
    expect(await screen.findByText("Não foi possível carregar o resto da ficha.")).toBeInTheDocument();
    expect(await section("Localização")).not.toHaveTextContent("fale com");
    server.use(http.get(at, answerAll));
    await userEvent.click(screen.getByRole("button", { name: "Tentar novamente" }));
    expect(await section("Anotações internas")).toBeInTheDocument();
    expect(screen.queryByText("Não foi possível carregar o resto da ficha.")).not.toBeInTheDocument();
  });

  it("is not asked in an individual account", async () => {
    server.use(http.get(at, () => HttpResponse.json({ data: saved })));
    open();
    await section("Preços");
    expect(others("Captação")).toBeNull();
    expect(asked).not.toContain("overview");
  });
});

describe("what is missing", () => {
  it("opens each section at the field", async () => {
    open({ missing: ["price", "area", "address", "description"], sale_price_cents: null, private_area: null, zip_code: null, description: null });
    const toggle = await screen.findByRole("button", { name: "Faltam 4 dados" });
    expect(toggle).toHaveAttribute("aria-expanded", "false");
    await userEvent.click(toggle);
    expect(screen.getByText("Nada disso impede usar o imóvel.")).toBeVisible();
    for (const [button, title, field] of [
      ["Preço", "Editar Preços", "Preço de venda"],
      ["Área", "Editar Características", "Área privativa (m²)"],
      ["CEP e número", "Editar Localização", "CEP"],
      ["Descrição", "Editar Descrição", "Descrição"],
    ]) {
      const opener = screen.getByRole("button", { name: button });
      await userEvent.click(opener);
      const dialog = await screen.findByRole("dialog", { name: title });
      expect(within(dialog).getByLabelText(field)).toHaveFocus();
      await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));
      await waitFor(() => expect(opener).toHaveFocus());
    }
  });

  it("leads to where photos are added while there is none", async () => {
    server.use(http.get(`${at}/photos`, () => HttpResponse.json({ data: [], meta: { version: 1 } })));
    open({ missing: ["description"], description: null });
    await userEvent.click(await screen.findByRole("button", { name: "Faltam 2 dados" }));
    const items = within(await section("Falta preencher")).getAllByRole("listitem");
    expect(items.map((item) => item.textContent)).toEqual(["Fotos", "Descrição"]);
    await userEvent.click(screen.getByRole("button", { name: "Fotos" }));
    expect(screen.getByRole("button", { name: "Adicionar fotos" })).toHaveFocus();
  });

  it.each([
    ["while they arrive by themselves", { data: [], meta: { version: 1, photos_waiting: { count: 3, reason: "arriving" } } }],
    ["when there is one", { data: [photo], meta: { version: 1 } }],
  ])("does not ask for photos %s", async (_, photos) => {
    server.use(http.get(`${at}/photos`, () => HttpResponse.json(photos)));
    open({ missing: ["description"], description: null });
    expect(await screen.findByRole("button", { name: "Falta 1 dado" })).toBeInTheDocument();
    await within(await section("Fotos")).findByText(photos.data.length ? "Capa" : "Nenhuma foto.");
    expect(screen.getByRole("button", { name: "Falta 1 dado" })).toBeInTheDocument();
  });

  it("counts one, and lands on the section when nothing is missing any more", async () => {
    open({ missing: ["description"], description: null });
    server.use(
      http.patch(at, async ({ request }) => {
        sent.push({ method: "PATCH", path: "", body: (await request.json()) as Record<string, unknown> });
        saved = { ...saved, description: "Sol da manhã.", missing: [] };
        return HttpResponse.json({ data: saved });
      }),
    );
    await userEvent.click(await screen.findByRole("button", { name: "Falta 1 dado" }));
    await userEvent.click(screen.getByRole("button", { name: "Descrição" }));
    const dialog = await screen.findByRole("dialog");
    await userEvent.type(within(dialog).getByLabelText("Descrição"), " Sol da manhã. ");
    await save(dialog);
    await waitFor(() => expect(screen.getByRole("heading", { level: 2, name: "Descrição" })).toHaveFocus());
    expect(sent[0].body).toEqual({ description: "Sol da manhã.", version: 3 });
    expect(others("Falta preencher")).toBeNull();
  });
});

describe("what is missing in a section of another feature", () => {
  const solve = vi.fn();
  const Content: ExtraSection["Content"] = ({ id, title, onMissing }) => (
    <>
      <h2>{title}</h2>
      <button onClick={() => onMissing(id, solve)}>Falta</button>
      <button onClick={() => onMissing(id, null)}>Não falta</button>
    </>
  );
  const extra: ExtraSection[] = [
    { id: "a", title: "Ao lado", group: "people", missing: { label: "Proprietário", before: "description" }, Content },
  ];

  it("is counted and listed in its place while the section says so", async () => {
    solve.mockReset();
    open({ missing: ["address", "description"], zip_code: null, description: null }, broker, extra);
    await userEvent.click(await screen.findByRole("button", { name: "Faltam 2 dados" }));
    await userEvent.click(screen.getByRole("button", { name: "Falta" }));
    expect(screen.getByRole("button", { name: "Faltam 3 dados" })).toBeInTheDocument();
    const items = within(await section("Falta preencher")).getAllByRole("listitem");
    expect(items.map((item) => item.textContent)).toEqual(["CEP e número", "Proprietário", "Descrição"]);
    await userEvent.click(screen.getByRole("button", { name: "Proprietário" }));
    expect(solve).toHaveBeenCalledOnce();
    await userEvent.click(screen.getByRole("button", { name: "Não falta" }));
    expect(screen.getByRole("button", { name: "Faltam 2 dados" })).toBeInTheDocument();
  });

  it("shows the list for it alone", async () => {
    open({ missing: [] }, broker, extra);
    await userEvent.click(await screen.findByRole("button", { name: "Falta" }));
    expect(screen.getByRole("button", { name: "Falta 1 dado" })).toBeInTheDocument();
  });
});

describe("situation", () => {
  it("offers what fits the purpose and saves the new one", async () => {
    open();
    const button = await screen.findByRole("button", { name: "Mudar situação" });
    await userEvent.click(button);
    const dialog = await screen.findByRole("dialog", { name: "Mudar situação" });
    expect(within(dialog).getAllByRole("radio").map((radio) => (radio as HTMLButtonElement).labels[0]?.textContent)).toEqual([
      "Disponível (situação atual)",
      "Reservado",
      "Vendido",
      "Fora do mercado",
    ]);
    await userEvent.click(within(dialog).getByRole("radio", { name: "Vendido" }));
    await save(dialog);
    expect(await screen.findByText("Situação alterada para Vendido.")).toBeInTheDocument();
    expect(sent).toEqual([{ method: "PUT", path: "status", body: { status: "sold", version: 3 } }]);
    await waitFor(() => expect(button).toHaveFocus());
  });

  it.each([
    ["rent", ["Alugado (situação atual)"]],
    ["sale_and_rent", ["Vendido", "Alugado (situação atual)"]],
  ] as const)("leaves only what a rental in force allows, for %s", async (purpose, labels) => {
    server.use(http.get(`${at}/rentals/situation`, () => HttpResponse.json({ data: { is_rented: true } })));
    open({ purpose, status: "rented" });
    await userEvent.click(await screen.findByRole("button", { name: "Mudar situação" }));
    const dialog = await screen.findByRole("dialog", { name: "Mudar situação" });
    expect(
      await within(dialog).findByText("Há uma locação em vigor. Para voltar ao mercado, encerre a locação."),
    ).toBeInTheDocument();
    expect(within(dialog).getAllByRole("radio").map((radio) => (radio as HTMLButtonElement).labels[0]?.textContent)).toEqual(labels);
  });

  it("drops the choice that the rental in force takes away", async () => {
    let answerRental = () => {};
    const held = new Promise<void>((resolve) => (answerRental = resolve));
    server.use(
      http.get(`${at}/rentals/situation`, async () => {
        await held;
        return HttpResponse.json({ data: { is_rented: true } });
      }),
    );
    open({ purpose: "rent", status: "rented" });
    await userEvent.click(await screen.findByRole("button", { name: "Mudar situação" }));
    const dialog = await screen.findByRole("dialog", { name: "Mudar situação" });
    await userEvent.click(within(dialog).getByRole("radio", { name: "Disponível" }));
    answerRental();
    await waitFor(() => expect(within(dialog).queryByRole("radio", { name: "Disponível" })).not.toBeInTheDocument());
    await waitFor(() => expect(within(dialog).getByRole("radio", { name: /^Alugado/ })).toBeChecked());
    await save(dialog);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(sent).toEqual([]);
  });

  it("sends nothing when it does not change, and never offers Vendido for a rent", async () => {
    open({ purpose: "rent" });
    await userEvent.click(await screen.findByRole("button", { name: "Mudar situação" }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).queryByRole("radio", { name: "Vendido" })).not.toBeInTheDocument();
    expect(within(dialog).getByRole("radio", { name: "Alugado" })).toBeInTheDocument();
    await save(dialog);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(sent).toEqual([]);
  });
});

describe("purpose, category and title", () => {
  it("lists what leaves, only what is filled, and confirms it", async () => {
    open({ purpose: "sale_and_rent", rent_cents: 250_000, available_from: "2027-01-10" });
    const dialog = await edit("Finalidade e título");
    await userEvent.selectOptions(within(dialog).getByLabelText("Categoria"), "Lote");
    expect(
      within(dialog).getByText(
        "Ao salvar, estes dados saem: área privativa, quartos, suítes, banheiros, vagas, andar, ano de construção e mobiliado.",
      ),
    ).toBeInTheDocument();
    expect(within(dialog).getByLabelText("Título")).toHaveValue("Lote, Setor Bueno");
    await userEvent.selectOptions(within(dialog).getByLabelText("Categoria"), "Studio");
    await userEvent.click(within(dialog).getByRole("radio", { name: "Venda" }));
    expect(within(dialog).getByText("Ao salvar, estes dados saem: o aluguel e a data de disponibilidade.")).toBeInTheDocument();
    await save(dialog);
    expect(await screen.findByText("Dados salvos.")).toBeInTheDocument();
    expect(sent[0].body).toEqual({ purpose: "sale", category: "studio", title: null, accepts_loss: true, version: 3 });
  });

  it("drops the area of the land when its unit changes", async () => {
    open({ category: "lot", private_area: null, bedrooms: null, suites: null, bathrooms: null, parking_spaces: null, floor: null, built_in: null, furnished: null, total_area: "450" });
    const dialog = await edit("Finalidade e título");
    await userEvent.selectOptions(within(dialog).getByLabelText("Categoria"), "Chácara");
    expect(within(dialog).getByText("Ao salvar, estes dados saem: área do terreno.")).toBeInTheDocument();
    await userEvent.selectOptions(within(dialog).getByLabelText("Categoria"), "Terreno");
    expect(within(dialog).queryByText(/estes dados saem/)).not.toBeInTheDocument();
    await save(dialog);
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0].body).not.toHaveProperty("accepts_loss");
  });

  it("asks again when the API finds a loss that the screen did not know", async () => {
    const message = "Ao salvar, estes dados saem: salas.";
    server.use(
      http.patch(at, async ({ request }) => {
        const body = (await request.json()) as Record<string, unknown>;
        sent.push({ method: "PATCH", path: "", body });
        return body.accepts_loss ? HttpResponse.json({ data: saved }) : refuse(422, message, "accepts_loss");
      }),
    );
    open();
    const dialog = await edit("Finalidade e título");
    await userEvent.selectOptions(within(dialog).getByLabelText("Categoria"), "Loft");
    await save(dialog);
    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent(message);
    expect(alert.parentElement).toHaveFocus();
    await save(dialog, "Salvar mesmo assim");
    await waitFor(() => expect(sent).toHaveLength(2));
    expect(sent[1].body.accepts_loss).toBe(true);
  });

  it("shows a refusal of the purpose in its field", async () => {
    const message = "Mude a situação do imóvel antes de trocar a finalidade.";
    server.use(http.patch(at, () => refuse(422, message, "purpose")));
    open({ status: "sold" });
    const dialog = await edit("Finalidade e título");
    await userEvent.click(within(dialog).getByRole("radio", { name: "Locação" }));
    await save(dialog);
    expect(await within(dialog).findByText(message)).toBeInTheDocument();
  });

  it("keeps a title written by hand, until the person goes back to the automatic one", async () => {
    open({ title: "Vista para o parque", title_is_manual: true });
    let dialog = await edit("Finalidade e título");
    const title = within(dialog).getByLabelText("Título");
    expect(title).toHaveAccessibleDescription(
      "Você escreveu este título. Ele não muda com os dados. Não escreva nome de pessoa: o título também aparece nos negócios e no Financeiro. Não escreva telefone nem o número do imóvel.",
    );
    await userEvent.selectOptions(within(dialog).getByLabelText("Categoria"), "Loft");
    expect(title).toHaveValue("Vista para o parque");
    await userEvent.click(within(dialog).getByRole("button", { name: "Voltar ao título automático" }));
    expect(title).toHaveValue("Loft de 3 quartos, Setor Bueno");
    expect(title).toHaveFocus();
    await save(dialog);
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0].body.title).toBeNull();
    dialog = await edit("Finalidade e título");
    await userEvent.type(within(dialog).getByLabelText("Título"), "!");
    await save(dialog);
    await waitFor(() => expect(sent).toHaveLength(2));
    expect(String(sent[1].body.title)).toMatch(/!$/);
  });
});

describe("prices", () => {
  it("sends only what the purpose has, and zero is a value for the charges", async () => {
    open();
    const dialog = await edit("Preços");
    expect(within(dialog).queryByLabelText("Aluguel por mês")).not.toBeInTheDocument();
    await retype(within(dialog).getByLabelText("Preço de venda"), "630000");
    await retype(within(dialog).getByLabelText("Condomínio por mês"), "0");
    await retype(within(dialog).getByLabelText("IPTU"), "");
    await userEvent.selectOptions(within(dialog).getByLabelText("Aceita permuta"), "Não");
    await save(dialog);
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0].body).toEqual({
      version: 3,
      sale_price_cents: 63_000_000,
      accepts_financing: true,
      accepts_exchange: false,
      condominium_fee_cents: 0,
      property_tax_cents: null,
      property_tax_period: null,
    });
  });

  it("asks for the period of the tax, and keeps the guarantees", async () => {
    open({ purpose: "rent", rent_cents: 250_000, property_tax_cents: null, property_tax_period: null, guarantees: ["deposit"] });
    const dialog = await edit("Preços");
    await userEvent.type(within(dialog).getByLabelText("IPTU"), "100");
    await userEvent.click(within(dialog).getByRole("checkbox", { name: "Fiador" }));
    await save(dialog);
    expect(await within(dialog).findByText("Informe o valor do IPTU e se ele é por mês ou por ano.")).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("radio", { name: "Por ano" }));
    await save(dialog);
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0].body).toMatchObject({ guarantees: ["deposit", "guarantor"], property_tax_cents: 10_000, property_tax_period: "yearly", available_from: null });
  });

  it("offers the versions of others instead of writing over them", async () => {
    server.use(http.patch(at, () => refuse(409, "Conflito", null, "conflict")));
    open();
    const dialog = await edit("Preços");
    await retype(within(dialog).getByLabelText("Preço de venda"), "1");
    saved = { ...saved, sale_price_cents: 70_000_000, version: 4 };
    await save(dialog);
    await userEvent.click(await within(dialog).findByRole("button", { name: "Recarregar" }));
    await waitFor(() => expect(within(dialog).getByLabelText("Preço de venda")).toHaveValue("700.000,00"));
  });

  // The first try reaches the server after its answer was given up, and makes the second stale.
  it.each(["closed", "open"])("does not say that nothing was saved after a lost answer when the next try is refused, with the sheet %s", async (sheet) => {
    let answer = () => {};
    const held = new Promise<void>((resolve) => (answer = resolve));
    let tries = 0;
    server.use(
      http.patch(at, async () => {
        tries += 1;
        if (tries === 1) return HttpResponse.error();
        await held;
        return refuse(409, "Conflito", null, "conflict");
      }),
    );
    open();
    const dialog = await edit("Preços");
    await retype(within(dialog).getByLabelText("Preço de venda"), "987654");
    await save(dialog);
    expect(await within(dialog).findByText(/^Não deu para confirmar se foi salvo\./)).toBeInTheDocument();
    await save(dialog);
    await waitFor(() => expect(tries).toBe(2));
    if (sheet === "closed") {
      await userEvent.keyboard("{Escape}");
      await userEvent.click(await screen.findByRole("button", { name: "Descartar" }));
      await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    }
    answer();
    const doubt = "O envio de “Editar Preços” pode ter sido salvo. Confira antes de repetir.";
    if (sheet === "closed") expect(await screen.findByText(doubt)).toBeInTheDocument();
    else {
      expect(await within(dialog).findByRole("button", { name: "Recarregar" })).toBeInTheDocument();
      expect(screen.queryByText(doubt)).not.toBeInTheDocument();
    }
    expect(screen.queryByText(/não foi salva/)).not.toBeInTheDocument();
  });

  it("reads the history of the prices by pages", async () => {
    const change = (day: number, from: number | null, to: number | null) => ({
      kind: "sale",
      from_cents: from,
      to_cents: to,
      changed_at: `2026-12-${day}T17:05:00Z`,
      changed_by: day === 21 ? null : { name: "Ana Exemplo" },
    });
    server.use(
      http.get(`${at}/price-changes`, ({ request }) =>
        new URL(request.url).searchParams.get("page") === "2"
          ? HttpResponse.json({ data: [change(20, null, 65_000_000)], meta: { page: 2, per_page: 2, total: 3 } })
          : HttpResponse.json({
              data: [change(23, 65_000_000, 63_000_000), change(21, 63_000_000, null)],
              meta: { page: 1, per_page: 2, total: 3 },
            }),
      ),
    );
    open();
    await userEvent.click(within(await section("Preços")).getByRole("button", { name: "Ver histórico de preços" }));
    const dialog = await screen.findByRole("dialog", { name: "Histórico de preços" });
    const rows = await within(dialog).findAllByRole("listitem");
    expect(rows[0]).toHaveTextContent("de R$ 650.000,00 → para R$ 630.000,00VendaAna Exemplo, 23/12/2026 14:05");
    expect(rows[1]).toHaveTextContent("Preço retiradoVendaAutor não disponível");
    await userEvent.click(within(dialog).getByRole("button", { name: "Carregar mais" }));
    expect(await within(dialog).findByText(/Preço informado:/)).toBeInTheDocument();
    expect(within(dialog).getAllByRole("listitem")).toHaveLength(3);
  });

  it("has no history before the first change", async () => {
    open({ has_price_history: false });
    await section("Preços");
    expect(screen.queryByRole("button", { name: "Ver histórico de preços" })).not.toBeInTheDocument();
  });
});

describe("features, location and texts", () => {
  it("shows the title that follows the bedrooms, and clears an emptied field", async () => {
    open();
    const dialog = await edit("Características");
    await retype(within(dialog).getByLabelText("Quartos"), "2");
    expect(within(dialog).getByText("Título: Apartamento de 2 quartos, Setor Bueno")).toBeInTheDocument();
    await retype(within(dialog).getByLabelText("Ano de construção"), "");
    await save(dialog);
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0].body).toMatchObject({ bedrooms: 2, built_in: null, private_area: "82.5", total_area: "95", floor: 0, furnished: false });
    expect(sent[0].body).not.toHaveProperty("rooms");
  });

  it("asks about a possible duplicate, and again when the address changes", async () => {
    const match = { id: "outro", code: "IM-0031", title: "Casa, Setor Bueno", district: "Setor Bueno", reason: "address" };
    server.use(
      http.post("*/api/properties/matches", async ({ request }) => {
        sent.push({ method: "POST", path: "matches", body: (await request.json()) as Record<string, unknown> });
        return HttpResponse.json({ data: [match] });
      }),
    );
    open({ unit: "30" });
    const dialog = await edit("Localização");
    await userEvent.type(within(dialog).getByLabelText("Unidade"), "2");
    await save(dialog);
    const question = await within(dialog).findByRole("group", { name: "Este imóvel já está cadastrado?" });
    expect(question).toHaveFocus();
    expect(question).toHaveTextContent("Mesmo endereço.");
    expect(within(question).getByRole("link", { name: "IM-0031, Casa, Setor Bueno (abre em nova aba)" })).toHaveAttribute("href", "/imoveis/outro");
    expect(sent).toEqual([
      {
        method: "POST",
        path: "matches",
        body: { zip_code: "74000-000", street: "Rua Inventada", number: "10", complement: null, block: "B", unit: "302", except_id: flat.id },
      },
    ]);
    await userEvent.type(within(dialog).getByLabelText("Unidade"), "1");
    expect(question).not.toBeInTheDocument();
    await save(dialog);
    await within(dialog).findByRole("group", { name: "Este imóvel já está cadastrado?" });
    await save(dialog, "Salvar mesmo assim");
    await waitFor(() => expect(sent).toHaveLength(3));
    expect(sent[2]).toMatchObject({ method: "PATCH", body: { unit: "3021", reference_points: ["A 200 m do parque"], zip_code: "74000-000" } });
  });

  it("knows that nothing was sent when only the check of the address failed", async () => {
    server.use(http.post("*/api/properties/matches", () => HttpResponse.error()));
    open();
    const dialog = await edit("Localização");
    await retype(within(dialog).getByLabelText("Número"), "11");
    await save(dialog);
    await within(dialog).findByRole("alert");
    expect(sent).toEqual([]);
    expect(dialog.querySelector("[data-unconfirmed]")).toBeNull();
  });

  it("does not ask again about an address that did not change", async () => {
    open();
    const dialog = await edit("Localização");
    await retype(within(dialog).getByLabelText("Bairro"), "Bairro Corrigido");
    await save(dialog);
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]).toMatchObject({ method: "PATCH", body: { district: "Bairro Corrigido" } });
  });

  it("says that the property leaves the site, only when the district, the city or the state changes", async () => {
    const { client } = open({ site: { is_checked: true, can_check: true, checkers: [] } });
    const leaves = () => within(dialog).queryByText(/este imóvel sai do site até alguém conferir/);
    const dialog = await edit("Localização");
    await retype(within(dialog).getByLabelText("Número"), "11");
    expect(within(dialog).queryByText(/este imóvel sai do site/)).not.toBeInTheDocument();
    await retype(within(dialog).getByLabelText("Bairro"), "Bairro Corrigido");
    // An account that may not have a site any more.
    expect(leaves()).not.toBeInTheDocument();
    act(() => void client.setQueryData(currentUserKey, (user: object) => ({ ...user, site_enabled: true })));
    await waitFor(() => expect(leaves()).toBeInTheDocument());
    await retype(within(dialog).getByLabelText("Bairro"), flat.district);
    expect(leaves()).not.toBeInTheDocument();
    await retype(within(dialog).getByLabelText("Estado (UF)"), "sp");
    expect(leaves()).toBeInTheDocument();
  });

  // In a town with a single postal code, only the street tells two apart.
  it("asks about the address when only the street changes", async () => {
    open();
    const dialog = await edit("Localização");
    await retype(within(dialog).getByLabelText("Rua"), "Rua Corrigida");
    await save(dialog);
    await waitFor(() => expect(sent).toHaveLength(2));
    expect(sent).toMatchObject([
      { path: "matches", body: { street: "Rua Corrigida" } },
      { method: "PATCH", body: { street: "Rua Corrigida" } },
    ]);
  });

  it("does not ask when only the street changes under the postal code of a street", async () => {
    open({ zip_code: "74230010" });
    const dialog = await edit("Localização");
    await retype(within(dialog).getByLabelText("Rua"), "Rua Corrigida");
    await save(dialog);
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]).toMatchObject({ method: "PATCH", body: { street: "Rua Corrigida" } });
  });

  it.each([
    ["was discarded", true],
    ["asks whether to discard", false],
  ])("saves nothing when the sheet %s during the check of the address", async (_, discards) => {
    let release = () => {};
    const held = new Promise<void>((resolve) => (release = resolve));
    const answered = vi.fn();
    server.use(
      http.post("*/api/properties/matches", async () => {
        await held;
        answered();
        return HttpResponse.json({ data: [] });
      }),
    );
    open();
    const dialog = await edit("Localização");
    await retype(within(dialog).getByLabelText("Número"), "11");
    await save(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    const question = await screen.findByRole("alertdialog", { name: "Descartar o que você digitou?" });
    if (discards) await userEvent.click(within(question).getByRole("button", { name: "Descartar" }));
    release();
    await waitFor(() => expect(answered).toHaveBeenCalled());
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(sent).toEqual([]);
    if (discards) return;
    await userEvent.click(within(question).getByRole("button", { name: "Continuar editando" }));
    await save(dialog);
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]).toMatchObject({ method: "PATCH", body: { number: "11" } });
  });

  it("does not ask without a number, and has no condominium for a house", async () => {
    open({ category: "house", number: null, condominium_name: null });
    const dialog = await edit("Localização");
    expect(within(dialog).queryByLabelText("Condomínio")).not.toBeInTheDocument();
    await retype(within(dialog).getByLabelText("CEP"), "7400");
    await save(dialog);
    expect(await within(dialog).findByText("CEP inválido. Informe os 8 números.")).toBeInTheDocument();
    await retype(within(dialog).getByLabelText("CEP"), "74000000");
    await userEvent.type(within(dialog).getByLabelText("Ponto 2"), "Perto da praça");
    await save(dialog);
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]).toMatchObject({ method: "PATCH", body: { reference_points: ["A 200 m do parque", "Perto da praça"] } });
    expect(sent[0].body).not.toHaveProperty("condominium_name");
  });

  it.each([
    ["closed while there is none", [], "false", "Nada ainda"],
    ["open when there is any", ["A 200 m do parque"], "true", ""],
  ])("starts the reference points %s", async (_, reference_points, isOpen, says) => {
    open({ reference_points });
    const dialog = await edit("Localização");
    const row = within(dialog).getByRole("button", { name: "Pontos de referência (opcional)" });
    expect(row).toHaveAttribute("aria-expanded", isOpen);
    expect(row).toHaveAccessibleDescription(says);
    if (isOpen === "false") await userEvent.click(row);
    expect(within(dialog).getByRole("textbox", { name: "Ponto 1" })).toHaveValue(reference_points[0] ?? "");
  });

  it("warns about a price in the description without blocking", async () => {
    open();
    const dialog = await edit("Descrição");
    const text = within(dialog).getByLabelText("Descrição");
    await retype(text, "Por R$ 650 mil");
    expect(within(dialog).getByText("A descrição cita um preço. Se o preço mudar, ela fica desatualizada.")).toBeInTheDocument();
    await save(dialog);
    await waitFor(() => expect(sent).toHaveLength(1));
  });

  it("clears the notes, and limits their size", async () => {
    open();
    const dialog = await edit("Anotações internas");
    const text = within(dialog).getByLabelText("Anotações internas");
    await userEvent.clear(text);
    await userEvent.click(text);
    await userEvent.paste("a".repeat(2001));
    await save(dialog);
    expect(await within(dialog).findByText("Use no máximo 2.000 caracteres.")).toBeInTheDocument();
    await userEvent.clear(text);
    await save(dialog);
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0].body).toEqual({ private_notes: null, version: 3 });
  });
});

describe("removed by somebody else while a sheet is open", () => {
  beforeEach(() => {
    server.use(http.patch(at, notFound), http.put(`${at}/status`, notFound));
  });
  const landsOnTitle = async () => {
    const title = await screen.findByRole("heading", { level: 1, name: "Não encontramos este imóvel" });
    await waitFor(() => expect(title).toHaveFocus());
  };

  it("goes to the title from a section", async () => {
    open();
    const dialog = await edit("Preços");
    await retype(within(dialog).getByLabelText("Preço de venda"), "1");
    server.use(http.get(at, notFound));
    await save(dialog);
    await landsOnTitle();
  });

  it("goes to the title from the situation", async () => {
    open();
    await userEvent.click(await screen.findByRole("button", { name: "Mudar situação" }));
    const dialog = await screen.findByRole("dialog");
    await userEvent.click(within(dialog).getByRole("radio", { name: "Reservado" }));
    server.use(http.get(at, notFound));
    await save(dialog);
    await landsOnTitle();
  });
});

describe("a property that the API refuses after it was read", () => {
  const families = ["property-owners", "property-registry-number", "property-files", "property-authorizations", "linked-owners"];
  const readings = (id: string) => [
    ...families.map((family) => ["customers", family, id]),
    [...propertyKey(id), "history"],
  ];
  const list = ["properties", "list", {}, 1, 20];
  const ofCustomer = ["customers", "contact-properties", "bia"];
  const referred = ["customers", "referred-properties", "bia"];
  const contact = ["customers", "contact", "bia"];
  // A whole page, because the history on the screen reads it by pages.
  const before = { pages: [{ data: [], meta: { page: 1, per_page: 20, total: 0 } }], pageParams: [1] };
  const reread = (client: ReturnType<typeof open>["client"]) =>
    act(() => client.refetchQueries({ queryKey: propertyKey(flat.id), exact: true }));

  it.each([
    ["403", () => refuse(403, "Sem permissão", null, "forbidden"), "Acesso não permitido", false],
    ["404", () => refuse(404, "Não encontrado", null, "not_found"), "Não encontramos este imóvel", true],
  ])("%s: takes away what was read, and it does not come back after a failure", async (_, answer, title, keepsOthers) => {
    const { client } = open();
    await section("Preços");
    for (const key of [...readings(flat.id), ...readings("outro"), propertyKey("outro"), list, ofCustomer, referred, contact]) {
      client.setQueryData(key, before);
    }
    server.use(http.get(at, answer));
    await reread(client);
    expect(await screen.findByRole("heading", { level: 1, name: title })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver imóveis" })).toHaveAttribute("href", "/imoveis");
    expect(screen.queryByRole("region", { name: "Preços" })).not.toBeInTheDocument();
    for (const key of [propertyKey(flat.id), ...readings(flat.id)]) expect(client.getQueryData(key), String(key)).toBeUndefined();
    for (const key of [propertyKey("outro"), ...readings("outro"), list, ofCustomer, referred]) {
      expect(client.getQueryData(key) !== undefined, String(key)).toBe(keepsOthers);
    }
    expect(client.getQueryData(contact)).toBeDefined();
    server.use(http.get(at, () => refuse(400)));
    await reread(client);
    expect(await screen.findByText("Não foi possível carregar este imóvel.")).toBeInTheDocument();
    expect(document.body).not.toHaveTextContent(flat.title);
  });

  it.each([
    ["new terms, which are only a question", () => refuse(403, "Aceite os termos", null, "terms_outdated")],
    ["a 404 that is not from the API", () => new HttpResponse("Not found", { status: 404 })],
  ])("goes on after %s", async (_, answer) => {
    const { client } = open();
    await section("Preços");
    server.use(http.get(at, answer));
    await reread(client);
    expect(screen.getByRole("heading", { level: 1, name: flat.title })).toBeInTheDocument();
    expect(client.getQueryData(propertyKey(flat.id))).toBeDefined();
  });

  it.each([
    ["forbidden", () => refuse(403, "Sem permissão", null, "forbidden"), "Acesso não permitido", false],
    ["gone", notFound, "Não encontramos este imóvel", true],
  ])("%s: closes the sheet, says that the text was lost and does not come back after a failure", async (_, refused, title, keepsOthers) => {
    const { client } = open();
    const dialog = await edit("Preços");
    await retype(within(dialog).getByLabelText("Preço de venda"), "1");
    client.setQueryData(propertyKey("outro"), { ...saved, id: "outro" });
    client.setQueryData(list, "read before");
    server.use(http.get(at, refused));
    await act(() => client.refetchQueries({ queryKey: propertyKey(flat.id), exact: true }));
    const heading = await screen.findByRole("heading", { level: 1, name: title });
    await waitFor(() => expect(heading).toHaveFocus());
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(await screen.findAllByText("O que você digitou não foi salvo.")).toHaveLength(1);
    expect(client.getQueryData(propertyKey(flat.id))).toBeUndefined();
    expect(client.getQueryData(propertyKey("outro")) !== undefined).toBe(keepsOthers);
    expect(client.getQueryData(list) !== undefined).toBe(keepsOthers);
    server.use(http.get(at, () => refuse(400)));
    await act(() => client.refetchQueries({ queryKey: propertyKey(flat.id), exact: true }));
    await screen.findByText("Não foi possível carregar este imóvel.");
    expect(document.body).not.toHaveTextContent(flat.title);
  });

  it("new terms are only a question: the page and the text stay", async () => {
    const { client } = open();
    const dialog = await edit("Preços");
    await retype(within(dialog).getByLabelText("Preço de venda"), "1");
    server.use(http.get(at, () => refuse(403, "Aceite os termos", null, "terms_outdated")));
    await act(() => client.refetchQueries({ queryKey: propertyKey(flat.id), exact: true }));
    expect(within(dialog).getByLabelText("Preço de venda")).toHaveValue("1");
  });
});

describe("history", () => {
  it("says that it arrived, without an author, and what is known of before", async () => {
    server.use(
      http.get(`${at}/history`, () =>
        list([
          { kind: "arrived", changed_at: "2026-12-23T17:05:00Z", changed_by: null },
          { kind: "status_changed", changed_at: "2026-12-22T17:05:00Z", changed_by: null },
          { kind: "price_changed", changed_at: "2026-12-21T17:05:00Z", changed_by: null, price: { kind: "sale" } },
          { kind: "updated", changed_at: "2026-12-20T17:05:00Z", changed_by: null, sections: [] },
        ]),
      ),
    );
    open();
    const rows = within(await section("Histórico"));
    expect((await rows.findAllByRole("listitem")).map(({ textContent }) => textContent)).toEqual([
      "Imóvel chegou de uma imobiliária23/12/2026 14:05",
      "Situação alteradaAutor não disponível, 22/12/2026 14:05",
      "Venda: Preço alteradoAutor não disponível, 21/12/2026 14:05",
      "Imóvel alteradoAutor não disponível, 20/12/2026 14:05",
    ]);
  });

  it("tells what changed, without the address", async () => {
    const by = { changed_by: { name: "Ana Exemplo" } };
    server.use(
      http.get(`${at}/history`, () =>
        list([
          { kind: "status_changed", changed_at: "2026-12-23T17:05:00Z", from_status: "available", to_status: "sold", ...by },
          { kind: "price_changed", changed_at: "2026-12-22T17:05:00Z", price: { kind: "rent", from_cents: 1, to_cents: 2 }, ...by },
          { kind: "updated", changed_at: "2026-12-21T17:05:00Z", sections: ["location", "private_notes"], changed_by: null },
          { kind: "registered", changed_at: "2026-12-20T17:05:00Z", ...by },
        ]),
      ),
    );
    open();
    const rows = await within(await section("Histórico")).findAllByRole("listitem");
    expect(rows.map((row) => row.firstChild?.textContent)).toEqual([
      "Situação alterada de Disponível para Vendido",
      "Locação: de R$ 0,01 → para R$ 0,02",
      "Localização alterada. Anotações internas alteradas",
      "Imóvel cadastrado",
    ]);
    expect(rows[2]).toHaveTextContent("Autor não disponível, 21/12/2026 14:05");
  });

  it("says that the referral changed, and why only when the API does", async () => {
    const changed = { kind: "updated", sections: ["referral"], changed_by: { name: "Ana Exemplo" } };
    server.use(
      http.get(`${at}/history`, () =>
        list([
          { ...changed, changed_at: "2026-12-23T17:05:00Z", reason: "Disse o nome errado" },
          { ...changed, changed_at: "2026-12-22T17:05:00Z" },
        ]),
      ),
    );
    open();
    const rows = await within(await section("Histórico")).findAllByRole("listitem");
    expect(rows[0]).toHaveTextContent(/^IndicaçãoMotivo: Disse o nome errado/);
    expect(rows[1]).not.toHaveTextContent("Motivo");
  });

  it("fails alone", async () => {
    server.use(http.get(`${at}/history`, () => refuse(400)));
    open();
    expect(await screen.findByText("Não foi possível carregar o histórico.")).toBeInTheDocument();
    expect(await section("Preços")).toBeInTheDocument();
  });
});

describe("a property whose owner was anonymized", () => {
  it("says so, keeps prices, history and removal, and takes no change", async () => {
    const erased = { from_status: "available", to_status: "off_market", changed_by: null };
    server.use(
      http.get(`${at}/history`, () =>
        list([
          { kind: "status_changed", changed_at: "2026-12-23T17:05:00Z", ...erased },
          { kind: "updated", changed_at: "2026-12-21T17:05:00Z", sections: ["owners", "registry_number"], changed_by: null },
        ]),
      ),
    );
    const Content = ({ title }: { title: string }) => <h2>{title}</h2>;
    open(
      { anonymized_at: "2026-12-23T17:05:00Z", status: "off_market", title: "Apartamento, Goiânia", district: "" },
      broker,
      [{ id: "proprietarios", title: "Proprietários", group: "people", Content }],
    );
    expect(await screen.findByRole("note")).toHaveTextContent(
      "Os dados deste imóvel foram apagados a pedido do proprietário. Ele não pode mais ser editado.",
    );
    expect(screen.getAllByRole("heading", { level: 2 }).map((heading) => heading.textContent)).toEqual([
      "Preços",
      "Histórico",
      "Remover imóvel",
    ]);
    expect(screen.getByText("Venda · Apartamento · Goiânia")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Editar|Mudar situação/ })).not.toBeInTheDocument();
    const rows = await within(await section("Histórico")).findAllByRole("listitem");
    expect(rows[0]).toHaveTextContent("Situação alterada de Disponível para Fora do mercadoAutor não disponível, 23/12/2026 14:05");
    expect(rows[1]).toHaveTextContent("Proprietários alterados. Matrícula alterada");
  });
});

describe("removing", () => {
  const confirm = async () => {
    await userEvent.click(await screen.findByRole("button", { name: "Remover imóvel" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover IM-0042?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover imóvel" }));
  };

  it("goes back to the list", async () => {
    server.use(
      http.delete(at, ({ request }) => {
        sent.push({ method: "DELETE", path: new URL(request.url).search, body: {} });
        return new HttpResponse(null, { status: 204 });
      }),
    );
    open();
    await confirm();
    expect(await screen.findByText("Imóvel removido.")).toBeInTheDocument();
    expect(sent).toEqual([{ method: "DELETE", path: "?version=3", body: {} }]);
    expect(replace).toHaveBeenCalledExactlyOnceWith("/imoveis");
  });

  it.each([
    ["was removed", 204, "Imóvel removido."],
    ["is not found", 404, "Não encontramos este imóvel. Ele pode já ter sido removido ou ter saído da sua lista."],
  ])("leaves whoever already left the page where they are when it %s", async (_, status, said) => {
    let finish = () => {};
    const held = new Promise<void>((resolve) => (finish = resolve));
    const answer = () => (status === 204 ? new HttpResponse(null, { status }) : refuse(404, "Não encontrado", null, "not_found"));
    server.use(http.delete(at, () => held.then(answer)));
    open();
    await confirm();
    await hidePage(true);
    if (status === 404) server.use(http.get(at, () => refuse(404, "Não encontrado", null, "not_found")));
    finish();
    expect(await screen.findByText(said)).toBeInTheDocument();
    expect(replace).not.toHaveBeenCalled();
  });

  it("does not say that it was removed when it is not there, and leaves nothing of it", async () => {
    const { client } = open();
    await screen.findByRole("button", { name: "Remover imóvel" });
    const gone = () => refuse(404, "Não encontrado", null, "not_found");
    server.use(http.delete(at, gone), http.get(at, gone));
    await confirm();
    expect(await screen.findByText("Não encontramos este imóvel. Ele pode já ter sido removido ou ter saído da sua lista.")).toBeInTheDocument();
    expect(screen.queryByText("Imóvel removido.")).not.toBeInTheDocument();
    expect(replace).toHaveBeenCalledExactlyOnceWith("/imoveis");
    expect(client.getQueryData(propertyKey(flat.id))).toBeUndefined();
  });

  it.each([
    ["is gone", true],
    ["is still there", false],
  ])("reads it again when the answer of the removal is lost: it %s", async (_, isGone) => {
    server.use(
      http.delete(at, () => {
        if (isGone) server.use(http.get(at, () => refuse(404, "Não encontrado", null, "not_found")));
        return HttpResponse.error();
      }),
    );
    open();
    await confirm();
    const doubt = "Não deu para confirmar se o imóvel foi removido. Verifique sua conexão e confira o imóvel antes de repetir.";
    const gone = "Não encontramos este imóvel. Ele pode já ter sido removido ou ter saído da sua lista.";
    expect(await screen.findByText(isGone ? gone : doubt)).toBeInTheDocument();
    expect(replace).toHaveBeenCalledTimes(isGone ? 1 : 0);
  });

  it("keeps the doubt on screen for whoever left the page, until another try is answered", async () => {
    let fail = () => {};
    const held = new Promise<void>((resolve) => (fail = resolve));
    server.use(http.delete(at, () => held.then(() => HttpResponse.error()), { once: true }));
    open();
    await confirm();
    await hidePage(true);
    fail();
    const doubt = /^Não deu para confirmar se o imóvel foi removido\./;
    const notice = (await screen.findByText(doubt)).closest<HTMLElement>("[data-sonner-toast]")!;
    expect(within(notice).getByRole("button", { name: "Fechar" })).toBeInTheDocument();
    await hidePage(false);
    server.use(http.delete(at, () => new HttpResponse(null, { status: 204 })));
    await confirm();
    expect(await screen.findByText("Imóvel removido.")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByText(doubt)).not.toBeInTheDocument());
  });

  it("still says that it may have been removed when the next try is refused because it changed", async () => {
    let answers = 0;
    server.use(http.delete(at, () => (++answers === 1 ? HttpResponse.error() : refuse(409, "Conflito", null, "conflict"))));
    open();
    for (const times of [1, 2]) {
      await confirm();
      await waitFor(() => expect(answers).toBe(times));
      expect(await screen.findByText(/^Não deu para confirmar se o imóvel foi removido\./)).toBeInTheDocument();
      expect(await screen.findByRole("button", { name: "Remover imóvel" })).toHaveAttribute("aria-disabled", "false");
    }
    expect(screen.queryByText(/não foi salva/)).not.toBeInTheDocument();
  });

  it("stays when somebody else changed the property", async () => {
    server.use(http.delete(at, () => refuse(409, "Conflito", null, "conflict")));
    open();
    await confirm();
    expect(await screen.findByText("Sua alteração não foi salva, porque estes dados mudaram em outro lugar.")).toBeInTheDocument();
    expect(replace).not.toHaveBeenCalled();
  });
});

describe("with deals", () => {
  const show = (counts: { open: number; closed: number }, property: Partial<Property> = {}, permissions = broker) => {
    const deals: DealSlots = {
      Create: () => <button type="button">Criar negócio</button>,
      CreateOfTeam: () => null,
      OfTeam: () => null,
      Counts: ({ children }) => children({ ...counts, total: counts.open + counts.closed }),
    };
    const extra: ExtraSection[] = [
      { id: "negocios", title: "Negócios", group: "people", staysErased: true, Content: ({ title }) => <h2>{title}</h2> },
    ];
    saved = { ...flat, ...property };
    return renderSignedIn(
      <>
        <PropertyPage id={flat.id} extra={extra} deals={deals} />
        <Toaster />
      </>,
      permissions,
    );
  };
  const notice = "Este imóvel tem um negócio fechado.";

  it.each([
    ["with a deal open", { open: 1, closed: 0 }, true],
    ["with only a closed one", { open: 0, closed: 1 }, false],
    ["without a deal", { open: 0, closed: 0 }, false],
  ])("says that the deals keep their value only %s", async (_, counts, isSaid) => {
    show(counts);
    const dialog = await edit("Preços");
    const help = "Os negócios em andamento continuam com o valor deles.";
    const price = within(dialog).getByLabelText("Preço de venda");
    if (isSaid) expect(price).toHaveAccessibleDescription(help);
    else expect(within(dialog).queryByText(help)).not.toBeInTheDocument();
  });

  it("offers to mark it as sold after a deal was closed", async () => {
    show({ open: 0, closed: 1 });
    expect(await screen.findByText(notice)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Marcar como vendido" }));
    expect(await screen.findByText("Situação alterada para Vendido.")).toBeInTheDocument();
    expect(sent).toEqual([{ method: "PUT", path: "status", body: { status: "sold", version: 3 } }]);
    expect(screen.queryByText(notice)).not.toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 1 })).toHaveFocus();
  });

  it("does not say that it was not marked when the answer was lost", async () => {
    server.use(http.put(`*/api/properties/${flat.id}/status`, () => HttpResponse.error()));
    show({ open: 0, closed: 1 });
    await userEvent.click(await screen.findByRole("button", { name: "Marcar como vendido" }));
    expect(
      await screen.findByText(
        "Não deu para confirmar se o imóvel foi marcado como vendido. Verifique sua conexão e confira a situação dele antes de repetir.",
      ),
    ).toBeInTheDocument();
  });

  it("takes it as marked when the property says so after a lost answer", async () => {
    server.use(
      http.put(`*/api/properties/${flat.id}/status`, () => {
        saved = { ...saved, status: "sold" };
        return HttpResponse.error();
      }),
    );
    show({ open: 0, closed: 1 });
    await userEvent.click(await screen.findByRole("button", { name: "Marcar como vendido" }));
    expect(await screen.findByText("Situação alterada para Vendido.")).toBeInTheDocument();
  });

  it("asks whether it was a sale when the property is also for rent", async () => {
    show({ open: 0, closed: 1 }, { purpose: "sale_and_rent", status: "rented" });
    expect(await screen.findByText(`${notice} Se foi uma venda, marque como vendido.`)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Marcar como vendido" })).toBeInTheDocument();
  });

  it("does not offer it with only open deals, nor to who cannot change the property", async () => {
    const { unmount } = show({ open: 2, closed: 0 });
    await screen.findByRole("button", { name: "Criar negócio" });
    expect(screen.queryByText(notice)).not.toBeInTheDocument();
    unmount();
    show({ open: 0, closed: 1 }, {}, ["property:read"]);
    await screen.findByRole("heading", { level: 1, name: flat.title });
    expect(screen.queryByText(notice)).not.toBeInTheDocument();
  });

  it("says that the open deals do not change with the situation", async () => {
    show({ open: 2, closed: 0 });
    await userEvent.click(await screen.findByRole("button", { name: "Mudar situação" }));
    const text = "2 negócios em andamento usam este imóvel. Eles não mudam.";
    await userEvent.click(await screen.findByRole("radio", { name: "Reservado" }));
    expect(screen.queryByText(text)).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("radio", { name: "Vendido" }));
    expect(screen.getByText(text)).toBeInTheDocument();
  });

  it("says that the deals stay when the property is removed", async () => {
    show({ open: 1, closed: 2 });
    await userEvent.click(await screen.findByRole("button", { name: "Remover imóvel" }));
    expect(await screen.findByRole("alertdialog")).toHaveTextContent(
      "Os 3 negócios ligados continuam, com o texto que já têm.",
    );
  });

  it("keeps only the list of deals of an anonymized property", async () => {
    show({ open: 0, closed: 1 }, { anonymized_at: "2026-12-20T15:00:00Z", status: "off_market" });
    expect(await screen.findByRole("heading", { level: 2, name: "Negócios" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Criar negócio" })).not.toBeInTheDocument();
    expect(screen.queryByText(notice)).not.toBeInTheDocument();
  });
});

it("stops showing the property on the screen once the role changed and the API refuses it", async () => {
  const { client } = renderSignedIn(<><PropertiesWatch /><PropertyPage id={flat.id} /></>, broker);
  expect(await screen.findByRole("heading", { level: 1, name: flat.title })).toBeInTheDocument();
  server.use(http.get(at, notFound));
  act(() => {
    client.setQueryData<components["schemas"]["CurrentUserDto"]>(currentUserKey, (user) =>
      user?.workspace ? { ...user, workspace: { ...user.workspace, role: "assistant" } } : undefined,
    );
  });
  expect(await screen.findByRole("heading", { level: 1, name: "Não encontramos este imóvel" })).toBeInTheDocument();
  expect(document.body).not.toHaveTextContent(flat.title);
});

describe("the deals of others, for the captor", () => {
  const listing: PropertyListing = { ...teamListing, captor: { name: "Ana Exemplo" }, following_captor_id: "membro-ana", is_captor: true, sees_everything: true };
  const followed = `${at}/followed-deals`;
  const show = (of: PropertyListing) => {
    saved = { ...flat, listing: of };
    server.use(http.get(`${at}/overview`, () => HttpResponse.json({ data: { ...flatOverview, listing: of } })));
    return renderSignedIn(<PropertyPage id={flat.id} />, broker, true, false, "agency");
  };

  it("says the stage and since when, and nothing that leads to the deal", async () => {
    const deals = [
      // The night before, in São Paulo.
      { stage: "visit", since: "2026-12-24T01:30:00Z", customer_name: "Rui I." },
      { stage: "closed", since: "2026-12-20T15:00:00Z", customer_name: "Bia T." },
      { stage: "proposal", since: null, customer_name: null },
    ];
    server.use(
      http.get(followed, ({ request }) => {
        const page = Number(new URL(request.url).searchParams.get("page"));
        return HttpResponse.json({ data: deals.slice((page - 1) * 2, page * 2), meta: { page, per_page: 2, total: 3 } });
      }),
    );
    show(listing);
    const block = within(await section("Negócios de outras pessoas"));
    await userEvent.click(await block.findByRole("button", { name: "Carregar mais" }));
    await waitFor(() => expect(block.getAllByRole("listitem")).toHaveLength(3));
    expect(block.getAllByRole("listitem").map(({ textContent }) => textContent)).toEqual([
      "Rui I.Visita desde 23/12/2026",
      "Bia T.Fechado em 20/12/2026",
      "ClienteProposta ",
    ]);
    expect(block.getAllByRole("listitem")[2]).toHaveFocus();
    expect(block.queryByRole("link")).toBeNull();
  });

  it("says when there is none, and fails by itself", async () => {
    server.use(http.get(followed, () => refuse(500)));
    show(listing);
    const block = within(await section("Negócios de outras pessoas"));
    expect(await block.findByText("Não foi possível carregar os negócios de outras pessoas.")).toBeInTheDocument();
    server.use(http.get(followed, () => list([])));
    await userEvent.click(block.getByRole("button", { name: "Tentar novamente" }));
    expect(await block.findByText("Nenhum negócio de outra pessoa com este imóvel.")).toBeInTheDocument();
  });

  it("leaves once the API says that somebody else is the captor", async () => {
    server.use(http.get(followed, () => refuse(403, "Sem permissão", null, "forbidden")));
    show(listing);
    await screen.findByRole("region", { name: "Negócios de outras pessoas" });
    server.use(http.get(`${at}/overview`, () => HttpResponse.json({ data: flatOverview })));
    await waitFor(() => expect(screen.queryByRole("region", { name: "Negócios de outras pessoas" })).not.toBeInTheDocument());
  });

  it.each([
    ["who is not the captor", { is_captor: false }],
    ["a captor who sees every deal", { following_captor_id: null }],
  ])("is not there nor asked for %s", async (_, change) => {
    const asked = vi.fn();
    server.use(http.get(followed, asked));
    show({ ...listing, ...change });
    await section("Preços");
    expect(screen.queryByRole("region", { name: "Negócios de outras pessoas" })).toBeNull();
    expect(asked).not.toHaveBeenCalled();
  });
});
