import { http, HttpResponse } from "msw";
import { useRef } from "react";
import { QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, onTestFinished, vi } from "vitest";
import { staleVersion } from "@/components/shared/messages";
import { photosLast } from "@/components/shared/listing-copy/use-seen-photos";
import { flat } from "@/features/properties/shared/test-support";
import type { components } from "@/lib/api/schema";
import { server } from "@/test/server";
import { useMySite } from "../api/use-my-site";
import { ListingsSection } from "./listings-section";
import { draft, listing, page, refuse, renderPanel, serveSite, takenOff } from "./test-support";

const { replace } = vi.hoisted(() => ({ replace: vi.fn() }));
vi.mock("next/navigation", () => ({ useRouter: () => ({ replace }) }));

type Listing = components["schemas"]["MySiteListingRowDto"];
type Draft = components["schemas"]["MySiteListingDto"];

const sale = { purpose: "sale" as const, price_cents: 100, authorization_ends_on: "2099-12-31", holds: [] };
const house = listing({ property_id: "0193e0a0-0000-7000-8000-0000000000f2", code: "IM-0043", title: "Casa Exemplo" });

function Section({ checking }: { checking?: string }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const { data: site } = useMySite(true);
  return (
    <>
      <h2 ref={headingRef} tabIndex={-1}>
        Imóveis no site
      </h2>
      {site && <ListingsSection site={site} headingRef={headingRef} checking={checking} />}
    </>
  );
}

let sent: { what: string; body: unknown }[];
let given: Draft;

function open({ chosen = [], others, checking }: { chosen?: Listing[]; others?: Listing[]; checking?: string } = {}) {
  serveSite({
    chosen,
    others,
    site: {
      state: "on",
      listings: { chosen: chosen.length, shown: 1, shown_for_sale: 1, shown_for_rent: 0, with_hold: 0, waiting_check: 0 },
    },
  });
  server.use(
    http.get("*/api/properties/:id", () => HttpResponse.json({ data: flat })),
    http.get("*/api/site/listings/:id", ({ params }) => HttpResponse.json({ data: { ...given, property_id: String(params.id) } })),
    http.put("*/api/site/listings/:id", async ({ params, request }) => {
      const body = (await request.json()) as components["schemas"]["SaveMySiteListingBody"];
      sent.push({ what: `PUT ${String(params.id).slice(-2)}`, body });
      if (body.version !== given.version || body.source_hash !== given.source_hash) return refuse(409, "Mudou", null, "conflict");
      return HttpResponse.json({ data: listing({ property_id: String(params.id), version: given.version + 1 }) });
    }),
    http.delete("*/api/site/listings/:id", ({ params, request }) => {
      sent.push({ what: `DELETE ${String(params.id).slice(-2)}`, body: new URL(request.url).searchParams.get("version") });
      given = takenOff(given);
      return HttpResponse.json({ data: takenOff(listing({ property_id: String(params.id), version: given.version - 1 })) });
    }),
    http.put("*/api/site/highlights", async ({ request }) => {
      const body = (await request.json()) as { property_ids: string[] };
      sent.push({ what: "highlights", body: body.property_ids.map((id) => id.slice(-2)) });
      return new HttpResponse(null, { status: 204 });
    }),
  );
  return renderPanel(<Section checking={checking} />);
}

beforeEach(() => {
  replace.mockClear();
  sent = [];
  given = draft();
});
afterEach(() => void toast.dismiss());

const click = async (name: string | RegExp, within_: ReturnType<typeof within> = screen) =>
  userEvent.click(await within_.findByRole("button", { name }));
// Nothing is saved before the data of the property are on the screen.
const read = (sheet: ReturnType<typeof within>) => sheet.findByText("Tipo");
const check = "Conferi os textos e as fotos: não têm nome, telefone nem endereço do proprietário, nem o condomínio, o bloco ou a unidade do imóvel.";

describe("choosing", () => {
  it("shows why the ones that may not go cannot be marked, and checks the marked ones one by one", async () => {
    const blocked = listing({
      property_id: "0193e0a0-0000-7000-8000-0000000000f3",
      code: "IM-0044",
      title: "Sala Exemplo",
      is_chosen: false,
      is_shown: false,
      holds: ["not_checked"],
      purposes: [{ ...sale, holds: ["no_authorization"] }],
    });
    const free = { is_chosen: false, is_shown: false, holds: ["not_checked" as const] };
    given = draft({ version: 0, is_chosen: false, photos: draft().photos.map((photo) => ({ ...photo, is_chosen: false })) });
    open({ others: [listing(free), { ...house, ...free }, blocked] });
    await click("Escolher imóveis");
    const sheet = within(await screen.findByRole("dialog", { name: "Escolher imóveis" }));
    await userEvent.click(await sheet.findByRole("checkbox", { name: "Só os que podem ir ao site" }));
    expect(await sheet.findByText("Falta a autorização para anunciar.")).toBeInTheDocument();
    expect(sheet.queryByRole("checkbox", { name: /Sala Exemplo/ })).not.toBeInTheDocument();
    await click("Conferir", sheet);
    expect(await sheet.findByText("Marque pelo menos um imóvel.")).toBeInTheDocument();
    await userEvent.click(sheet.getByRole("checkbox", { name: /IM-0042/ }));
    await userEvent.click(sheet.getByRole("checkbox", { name: /IM-0043/ }));
    await click("Conferir 2", sheet);

    const checking = within(await screen.findByRole("dialog", { name: "Conferir textos e fotos" }));
    expect(checking.getByText("1 de 2")).toBeInTheDocument();
    // Never chosen before: every photo starts marked.
    expect(await checking.findByRole("checkbox", { name: "Mostrar a foto 1" })).toBeChecked();
    await read(checking);
    await click("Salvar e pôr no site", checking);
    expect(await checking.findByText("Marque que você conferiu.")).toBeInTheDocument();
    expect(sent).toEqual([]);
    await userEvent.click(checking.getByRole("checkbox", { name: check }));
    await click("Salvar e pôr no site", checking);
    expect(await checking.findByText("2 de 2")).toBeInTheDocument();
    await waitFor(() => expect(checking.getByRole("heading", { name: "Conferir textos e fotos" })).toHaveFocus());
    await read(checking);
    await userEvent.click(await checking.findByRole("checkbox", { name: check }));
    await click("Salvar e pôr no site", checking);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(sent.map(({ what }) => what)).toEqual(["PUT f1", "PUT f2"]);
    expect(sent[0].body).toEqual({
      version: 0,
      source_hash: "lido",
      title: null,
      description: "Sol da manhã.",
      photos: given.photos.map(({ caption, photo_id }) => ({ photo_id, caption })),
      is_checked: true,
      accepts_findings: false,
      seen_photo_ids: given.photos.map(({ photo_id }) => photo_id),
    });
  });
});

describe("checking the texts", () => {
  it("does not publish what was read before the property changed, and shows what is there now", async () => {
    const free = { version: 0, is_chosen: false };
    given = draft(free);
    open({ checking: listing().property_id });
    const sheet = within(await screen.findByRole("dialog", { name: "Conferir textos e fotos" }));
    await read(sheet);
    await userEvent.click(await sheet.findByRole("checkbox", { name: check }));
    given = draft({ ...free, source_hash: "mudou", site_description: "Texto corrigido." });
    await click("Salvar e pôr no site", sheet);
    expect(await sheet.findByText(staleVersion)).toBeInTheDocument();
    expect(sent[0].body).toMatchObject({ version: 0, source_hash: "lido" });
    await click("Recarregar", sheet);
    await waitFor(() => expect(sheet.getByRole("textbox", { name: "Descrição no site" })).toHaveValue("Texto corrigido."));
    expect(sheet.getByRole("checkbox", { name: check })).not.toBeChecked();
  });

  it("saves with the version that the texts were read with, also when the draft is read again under the form", async () => {
    const { client } = open({ chosen: [listing()], checking: listing().property_id });
    const sheet = within(await screen.findByRole("dialog", { name: "Conferir textos e fotos" }));
    await read(sheet);
    await userEvent.click(await sheet.findByRole("checkbox", { name: check }));
    given = draft({ version: 4, site_description: "Texto de outro aparelho.", photos: draft().photos.toReversed() });
    await act(() => client.refetchQueries({ queryKey: ["my-site", "draft"] }));
    await click("Salvar", sheet);
    expect(await sheet.findByText(staleVersion)).toBeInTheDocument();
    expect(sent[0].body).toMatchObject({ version: 3, description: "Sol da manhã." });
    await click("Recarregar", sheet);
    await waitFor(() => expect(sheet.getByRole("textbox", { name: "Descrição no site" })).toHaveValue("Texto de outro aparelho."));
  });

  it("never opens with the data of the property that were read before", async () => {
    open({ chosen: [listing({ has_changed_text: true })] });
    await click(/Ver a diferença/);
    expect(await within(await screen.findByRole("dialog")).findByText(flat.district)).toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    let answer = () => {};
    const isAsked = new Promise<void>((resolve) => (answer = resolve));
    server.use(
      http.get("*/api/properties/:id", async () => {
        await isAsked;
        return HttpResponse.json({ data: { ...flat, district: "Setor Novo" } });
      }),
    );
    await click(/Ver a diferença/);
    const sheet = within(await screen.findByRole("dialog"));
    await sheet.findByRole("textbox", { name: "Descrição no site" });
    expect(sheet.queryByText(flat.district)).not.toBeInTheDocument();
    answer();
    expect(await sheet.findByText("Setor Novo")).toBeInTheDocument();
  });

  it("reads the addresses of the photos again on coming back to the tab only after they ended", async () => {
    let reads = 0;
    open({ chosen: [listing()], checking: listing().property_id });
    server.use(
      http.get("*/api/site/listings/:id", () => {
        reads += 1;
        const photos = draft().photos.map((photo) => ({ ...photo, images: [{ ...photo.images[0], url: `https://arquivos.exemplo/leitura-${reads}` }] }));
        return HttpResponse.json({ data: draft({ photos }) });
      }),
    );
    const sheet = within(await screen.findByRole("dialog", { name: "Conferir textos e fotos" }));
    const image = await sheet.findByRole("img", { name: "Foto 1 de 2" });
    const comeBack = () => act(async () => void fireEvent(document, new Event("visibilitychange", { bubbles: true })));
    await comeBack();
    expect(reads).toBe(1);
    const now = vi.spyOn(Date, "now").mockReturnValue(Date.now() + photosLast + 1);
    onTestFinished(() => now.mockRestore());
    await comeBack();
    await waitFor(() => expect(image).toHaveAttribute("src", "https://arquivos.exemplo/leitura-2"));
  });

  it("shows what was found, asks for the check again, and accepts only the same texts", async () => {
    open({ chosen: [listing()], checking: listing().property_id });
    const findings = "Os textos parecem ter: telefone “(62) 99999-0000”. Confira antes de salvar.";
    const bodies: components["schemas"]["SaveMySiteListingBody"][] = [];
    server.use(
      http.put("*/api/site/listings/:id", async ({ request }) => {
        const body = (await request.json()) as (typeof bodies)[number];
        bodies.push(body);
        return body.accepts_findings
          ? HttpResponse.json({ data: listing({ version: 4 }) })
          : refuse(422, findings, "accepts_findings", "validation_error");
      }),
    );
    const sheet = within(await screen.findByRole("dialog", { name: "Conferir textos e fotos" }));
    await read(sheet);
    const mark = await sheet.findByRole("checkbox", { name: check });
    const description = sheet.getByRole("textbox", { name: "Descrição no site" });
    await userEvent.click(mark);
    await click("Salvar", sheet);
    expect(await sheet.findByText(findings)).toBeInTheDocument();
    expect(mark).not.toBeChecked();

    await userEvent.type(description, " Mais.");
    await userEvent.click(mark);
    await click("Salvar", sheet);
    await waitFor(() => expect(bodies).toHaveLength(2));
    await waitFor(() => expect(mark).not.toBeChecked());
    await userEvent.click(mark);
    await click("Salvar", sheet);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(bodies.map(({ accepts_findings }) => accepts_findings)).toEqual([false, false, true]);
  });

  it("offers the text that changed in the property, and says that a photo taken off does not go at once", async () => {
    given = draft({ has_changed_text: true, property_description: "Texto novo do imóvel." });
    open({ chosen: [listing({ has_changed_text: true })] });
    await click(/Ver a diferença/);
    const sheet = within(await screen.findByRole("dialog"));
    expect(await sheet.findByText("Texto novo do imóvel.")).toBeInTheDocument();
    expect(sheet.getByText(/Quem já abriu o site pode ver a foto por até 1 hora\./)).toBeInTheDocument();
    await click("Usar o do imóvel", sheet);
    expect(sheet.getByRole("textbox", { name: "Descrição no site" })).toHaveValue("Texto novo do imóvel.");
  });
});

it("opens the check of each property that the address asks for, also the same one again", async () => {
  window.history.replaceState(null, "", "/meu-site");
  onTestFinished(() => window.history.replaceState(null, "", "/"));
  const { client, rerender } = open({ chosen: [listing(), house], checking: listing().property_id });
  const seen: string[] = [];
  server.use(
    http.get("*/api/site/listings/:id", ({ params }) => {
      seen.push(String(params.id).slice(-2));
      return HttpResponse.json({ data: { ...given, property_id: String(params.id) } });
    }),
  );
  await screen.findByRole("dialog", { name: "Conferir textos e fotos" });
  await userEvent.keyboard("{Escape}");
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  // Without it, the same property, asked for again, would be the address that is already there.
  expect(replace).toHaveBeenCalledExactlyOnceWith("/meu-site", { scroll: false });
  const go = (checking?: string) =>
    rerender(
      <QueryClientProvider client={client}>
        <Section checking={checking} />
      </QueryClientProvider>,
    );
  go();
  go(listing().property_id);
  await screen.findByRole("dialog", { name: "Conferir textos e fotos" });
  await userEvent.keyboard("{Escape}");
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  go(house.property_id);
  expect(await screen.findByRole("dialog", { name: "Conferir textos e fotos" })).toBeInTheDocument();
  await waitFor(() => expect(seen).toEqual(["f1", "f1", "f2"]));
});

it("does not send a photo without an image, and shows the refusal of the photos", async () => {
  const [ready, failed] = draft().photos;
  given = draft({ photos: [ready, { ...failed, images: [] }] });
  open({ chosen: [listing()], checking: listing().property_id });
  const why = "Uma das fotos não está mais no imóvel ou ainda não está pronta. Atualize a página.";
  server.use(
    http.put(
      "*/api/site/listings/:id",
      async ({ request }) => {
        sent.push({ what: "refused", body: await request.json() });
        return refuse(422, why, "photos", "validation_error");
      },
      { once: true },
    ),
  );
  const sheet = within(await screen.findByRole("dialog", { name: "Conferir textos e fotos" }));
  await read(sheet);
  await userEvent.click(await sheet.findByRole("checkbox", { name: check }));
  await click("Salvar", sheet);
  expect((await sheet.findByText(why)).closest("[tabindex]")).toHaveFocus();
  expect(sent[0].body).toMatchObject({
    photos: [{ photo_id: ready.photo_id, caption: ready.caption }],
    seen_photo_ids: [ready.photo_id],
  });
});

it("does not save before the data of the property were on the screen", async () => {
  open({ chosen: [listing()], checking: listing().property_id });
  let isDown = true;
  server.use(http.get("*/api/properties/:id", () => (isDown ? refuse(500) : HttpResponse.json({ data: flat }))));
  const sheet = within(await screen.findByRole("dialog", { name: "Conferir textos e fotos" }));
  await sheet.findByText("Não foi possível carregar os dados do imóvel.");
  await userEvent.click(sheet.getByRole("checkbox", { name: check }));
  await click("Salvar", sheet);
  const why = /Os dados do imóvel ainda não apareceram/;
  expect((await sheet.findByText(why)).closest("[tabindex]")).toHaveFocus();
  expect(sent).toEqual([]);
  isDown = false;
  await click("Tentar novamente", sheet);
  await waitFor(() => expect(sheet.queryByText(why)).not.toBeInTheDocument());
  await click("Salvar", sheet);
  await waitFor(() => expect(sent).toHaveLength(1));
});

it("shows, before the check, everything of the property that the site shows", async () => {
  open({ chosen: [listing()], checking: listing().property_id });
  server.use(
    http.get("*/api/properties/:id", () =>
      HttpResponse.json({ data: { ...flat, category: "office", status: "reserved", rooms: 2, floors: 1, built_in: 2015, furnished: false, private_bathroom: true } }),
    ),
  );
  const sheet = within(await screen.findByRole("dialog", { name: "Conferir textos e fotos" }));
  const valueOf = async (label: string) => (await sheet.findByText(label)).nextElementSibling?.textContent;
  expect(await valueOf("Tipo")).toBe("Sala");
  expect(await valueOf("Situação")).toBe("Reservado");
  expect(await valueOf("Salas")).toBe("2");
  expect(await valueOf("Andares do imóvel")).toBe("1");
  expect(await valueOf("Ano de construção")).toBe("2015");
  expect(await valueOf("Mobiliado")).toBe("Não");
  expect(await valueOf("Banheiro privativo")).toBe("Sim");
});

it("renews the addresses of the photos when they are over, and keeps what was typed", async () => {
  const { client } = open({ chosen: [listing()], checking: listing().property_id });
  const sheet = within(await screen.findByRole("dialog", { name: "Conferir textos e fotos" }));
  const title = await sheet.findByRole("textbox", { name: "Título no site" });
  await userEvent.type(title, "Casa clara");
  const photo = () => sheet.getByRole("img", { name: "Foto 1 de 2" });
  const images = [{ url: "https://arquivos.exemplo/renovada", width: 320, height: 240 }];
  given = draft({ photos: draft().photos.toReversed().map((each) => ({ ...each, images })) });
  const key = ["my-site", "draft", listing().property_id];
  await act(async () => {
    client.setQueryData(key, (old: Draft) => ({ ...old }), { updatedAt: Date.now() - 11 * 60_000 });
    // The screen hears of it in a timer.
    await new Promise((resolve) => setTimeout(resolve));
  });
  fireEvent.error(photo());
  await waitFor(() => expect(photo()).toHaveAttribute("src", "https://arquivos.exemplo/renovada"));
  expect(title).toHaveValue("Casa clara");
  expect(sheet.getByRole("textbox", { name: "Legenda da foto 1 (opcional)" })).toHaveValue("Sala");
});

it("does not publish a photo that did not open, nor counts it as seen", async () => {
  const { client } = open({ chosen: [listing()], checking: listing().property_id });
  const sheet = within(await screen.findByRole("dialog", { name: "Conferir textos e fotos" }));
  await read(sheet);
  fireEvent.error(await sheet.findByRole("img", { name: "Foto 2 de 2" }));
  expect(await sheet.findByText(/^A foto 2 não abriu, e fica fora do site se você salvar assim\./)).toBeInTheDocument();
  expect(sheet.queryByRole("checkbox", { name: "Mostrar a foto 2" })).not.toBeInTheDocument();
  // Its address is still good.
  expect(client.isFetching({ queryKey: ["my-site", "draft"] })).toBe(0);
  await userEvent.click(sheet.getByRole("checkbox", { name: check }));
  await click("Salvar", sheet);
  await waitFor(() => expect(sent).toHaveLength(1));
  const [opened] = draft().photos;
  expect(sent[0].body).toMatchObject({ photos: [{ photo_id: opened.photo_id, caption: opened.caption }], seen_photo_ids: [opened.photo_id] });
});

it("opens each photo in the size that the public sees", async () => {
  const sizes = [320, 1920].map((width) => ({ url: `https://arquivos.exemplo/foto-${width}`, width, height: width }));
  given = draft({ photos: draft().photos.map((photo) => ({ ...photo, images: sizes })) });
  open({ chosen: [listing()], checking: listing().property_id });
  const photo = await screen.findByRole("link", { name: /^Foto 1 de 2/ });
  expect(photo).toHaveAttribute("href", "https://arquivos.exemplo/foto-1920");
  expect(photo).toHaveAttribute("target", "_blank");
});

describe("a property on the site", () => {
  it("is taken off, with the way back while its text is the checked one", async () => {
    const [shown, leftOut] = draft().photos;
    given = draft({ site_title: "Casa clara", photos: [shown, { ...leftOut, is_chosen: false }] });
    open({ chosen: [listing(), house] });
    await click("Mais ações de IM-0042");
    await click("Tirar do site IM-0042");
    expect(await screen.findByText("Imóvel fora do site.")).toBeInTheDocument();
    expect(screen.getByText("Quem já abriu o site pode ver a foto por até 1 hora.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByText("Casa Exemplo").closest("li")).toHaveFocus());
    await click("Desfazer");
    expect(await screen.findByText("Imóvel de volta ao site.")).toBeInTheDocument();
    expect(sent.map(({ what }) => what)).toEqual(["DELETE f1", "PUT f1"]);
    expect(sent[0].body).toBe("3");
    expect(sent[1].body).toEqual({
      version: 4,
      source_hash: "lido",
      title: "Casa clara",
      description: "Sol da manhã.",
      photos: [{ photo_id: shown.photo_id, caption: "Sala" }],
      is_checked: true,
      accepts_findings: true,
      // The photos that came after the check are still to be seen.
      keeps_new_photos: true,
    });
  });

  it.each<[string, number, string[] | undefined, string | undefined]>([
    ["with room", 1, ["f2", "f1", "a1"], undefined],
    ["with 6 others now", 5, undefined, "Confira os destaques: ele pode ter ficado fora."],
  ])("comes back to its place in the highlights, %s", async (_when, others, order, warning) => {
    const more = Array.from({ length: others }, (_, place) =>
      listing({ property_id: `0193e0a0-0000-7000-8000-0000000000a${place + 1}`, code: `IM-000${place}`, highlight_position: place + 3 }),
    );
    const first = { ...house, highlight_position: 1 };
    open({ chosen: [first, listing({ highlight_position: 2 }), ...more] });
    await click("Mais ações de IM-0042");
    await click("Tirar do site IM-0042");
    expect(await screen.findByText("Imóvel fora do site.")).toBeInTheDocument();
    server.use(http.get("*/api/site/listings", () => page([first, listing(), ...more])));
    await click("Desfazer");
    expect(await screen.findByText("Imóvel de volta ao site.")).toBeInTheDocument();
    if (warning) expect(screen.getByText(warning)).toBeInTheDocument();
    expect(sent.find(({ what }) => what === "highlights")?.body).toEqual(order);
  });

  it.each<[string, () => Draft]>([
    ["changed in another device", () => ({ ...given, site_description: "Outro texto.", version: given.version + 1 })],
    ["changed in the property", () => ({ ...given, has_changed_text: true })],
  ])("does not come back with a text that was %s after it left", async (_where, change) => {
    open({ chosen: [listing(), house] });
    await click("Mais ações de IM-0042");
    await click("Tirar do site IM-0042");
    expect(await screen.findByText("Imóvel fora do site.")).toBeInTheDocument();
    given = change();
    await click("Desfazer");
    expect(await screen.findByText(/Sua alteração não foi salva/)).toBeInTheDocument();
    expect(sent.map(({ what }) => what)).toEqual(["DELETE f1"]);
  });

  it("does not come back by the notice when nobody read the text that is there now", async () => {
    open({ chosen: [listing({ has_changed_text: true })] });
    await click("Mais ações de IM-0042");
    await click("Tirar do site IM-0042");
    expect(await screen.findByText("Imóvel fora do site.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Desfazer" })).not.toBeInTheDocument();
  });

  it("says that nobody knows when the answer is lost", async () => {
    open({ chosen: [listing()] });
    server.use(http.delete("*/api/site/listings/:id", () => HttpResponse.error()));
    await click("Mais ações de IM-0042");
    await click("Tirar do site IM-0042");
    expect(await screen.findByText(/Não deu para confirmar se o imóvel saiu do site/)).toBeInTheDocument();
    expect(screen.queryByText("Imóvel fora do site.")).not.toBeInTheDocument();
  });

  it("leads to what is missing, with the other reasons one press away", async () => {
    open({
      chosen: [listing({ is_shown: false, holds: ["no_photo"], purposes: [{ ...sale, holds: ["no_authorization", "no_price"] }] })],
    });
    const row = within(await screen.findByRole("listitem"));
    expect(row.getAllByRole("link")).toHaveLength(1);
    await click(/^e mais 2/, row);
    expect(row.getAllByRole("link").map((link) => link.getAttribute("href"))).toEqual(
      expect.arrayContaining([expect.stringMatching(/#autorizacao$/), expect.stringMatching(/#precos$/), expect.stringMatching(/#fotos$/)]),
    );
  });

  it("goes to the highlights and changes place with buttons", async () => {
    open({ chosen: [listing({ highlight_position: 1 }), { ...house, highlight_position: 2 }] });
    await click("Depois: IM-0042");
    await waitFor(() => expect(sent).toEqual([{ what: "highlights", body: ["f2", "f1"] }]));
    expect(await screen.findByText("Destaque movido para a posição 2 de 2.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Antes: IM-0042" })).toHaveAttribute("aria-disabled", "true");
  });

  it("says why nothing can be highlighted when the highlights do not load", async () => {
    open({ chosen: [listing()] });
    let isDown = true;
    // Only the reading of all of them asks for 100.
    server.use(
      http.get("*/api/site/listings", ({ request }) =>
        isDown && new URL(request.url).searchParams.get("per_page") === "100" ? refuse(500) : undefined,
      ),
    );
    await click("Mais ações de IM-0042");
    expect(await screen.findByText("Não foi possível carregar os destaques.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Pôr em destaque IM-0042" })).not.toBeInTheDocument();
    isDown = false;
    await click("Tentar novamente");
    await click("Pôr em destaque IM-0042");
    await waitFor(() => expect(sent).toEqual([{ what: "highlights", body: ["f1"] }]));
  });

  it("takes no seventh highlight", async () => {
    const chosen = [1, 2, 3, 4, 5, 6, 7].map((place) =>
      listing({ property_id: `0193e0a0-0000-7000-8000-0000000000a${place}`, code: `IM-000${place}`, highlight_position: place < 7 ? place : null }),
    );
    open({ chosen });
    await screen.findByText("Em destaque (6 de 6)");
    await click("Mais ações de IM-0007");
    expect(screen.getByText("Você já tem 6 em destaque. Tire um antes.")).toBeVisible();
  });
});
