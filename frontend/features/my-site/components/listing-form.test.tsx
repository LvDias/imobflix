import { http, HttpResponse } from "msw";
import { useRef } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { Sheet, SheetContent, SheetTitle } from "@/components/ui/sheet";
import {
  checkLabel,
  draft as deskDraft,
  nextStep,
  refuse,
  renderAs,
  serveDesk,
} from "@/features/catalogue/offer/components/test-support";
import { CatalogueWatch } from "@/features/catalogue/shared/components/catalogue-watch";
import { flat } from "@/features/properties/shared/test-support";
import { deskDraftKey } from "@/lib/catalogue-keys";
import { currentUserKey } from "@/lib/session";
import { server } from "@/test/server";
import { ListingForm } from "./listing-form";
import { draft, listing } from "./test-support";

const Preview = () => <p>Prévia</p>;

function Form() {
  const titleRef = useRef<HTMLHeadingElement>(null);
  return (
    // Not modal: the buttons of these tests are outside it.
    <Sheet open modal={false}>
      <SheetContent aria-describedby={undefined}>
        <SheetTitle ref={titleRef} tabIndex={-1}>
          Conferir
        </SheetTitle>
        <ListingForm id={flat.id} titleRef={titleRef} onSaved={() => {}} Preview={Preview} />
      </SheetContent>
    </Sheet>
  );
}

let asked: string[];
beforeEach(() => {
  asked = [];
  server.events.on("request:start", ({ request }) => void asked.push(new URL(request.url).pathname));
  serveDesk({ opened: deskDraft({ new_photos: 2, audience: null, offer_id: null, is_shown: false, is_on_site: true, holds: ["partners_not_confirmed"] }) });
  server.use(http.get("*/api/site/listings/:id", () => HttpResponse.json({ data: draft() })));
});
afterEach(() => server.events.removeAllListeners("request:start"));

const catalogueRequests = () => asked.filter((path) => path.startsWith("/api/catalogue"));

it("is the form of the site, without a request to the catalogue, while that is off", async () => {
  renderAs(<Form />, { catalogue_enabled: false, site_enabled: true });
  expect(await screen.findByRole("textbox", { name: "Título no site" })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Salvar" })).toBeInTheDocument();
  expect(screen.queryByText(/^Etapa/)).not.toBeInTheDocument();
  expect(catalogueRequests()).toEqual([]);
});

it("sends what it always sent, while the catalogue is off", async () => {
  const sent: unknown[] = [];
  server.use(
    http.put("*/api/site/listings/:id", async ({ request }) => {
      sent.push(await request.json());
      return HttpResponse.json({ data: listing() });
    }),
  );
  renderAs(<Form />, { catalogue_enabled: false, site_enabled: true });
  await userEvent.click(await screen.findByRole("checkbox", { name: checkLabel }));
  await screen.findByText("Tipo");
  await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
  await waitFor(() => expect(sent).toHaveLength(1));
  expect(sent).toEqual([
    {
      version: 3,
      source_hash: "lido",
      title: null,
      description: "Sol da manhã.",
      photos: draft().photos.map(({ caption, photo_id }) => ({ caption, photo_id })),
      is_checked: true,
      accepts_findings: false,
      seen_photo_ids: draft().photos.map(({ photo_id }) => photo_id),
    },
  ]);
  expect(catalogueRequests()).toEqual([]);
});

it("never reads the catalogue, which is audited, for a property only for rent", async () => {
  server.use(http.get("*/api/properties/:id", () => HttpResponse.json({ data: { ...flat, purpose: "rent" } })));
  renderAs(<Form />, { site_enabled: true });
  expect(await screen.findByRole("textbox", { name: "Título no site" })).toBeInTheDocument();
  expect(catalogueRequests()).toEqual([]);
});

it("keeps out of the catalogue one that is only on the site, until somebody marks it", async () => {
  renderAs(<Form />, { site_enabled: true });
  await userEvent.click(await screen.findByRole("checkbox", { name: checkLabel }));
  expect(screen.getByText(/2 fotos novas ainda não aparecem para os outros\./)).toBeInTheDocument();
  await nextStep(screen, "Onde aparece");
  expect(screen.getByRole("checkbox", { name: "No meu site" })).toBeChecked();
  expect(screen.getByRole("checkbox", { name: "No catálogo" })).not.toBeChecked();
  expect(screen.getByText("Este imóvel não está no catálogo.")).toBeInTheDocument();
  await waitFor(() => expect(screen.getByRole("button", { name: "Salvar" })).toBeEnabled());
});

it.each<[string, () => void]>([
  ["does not take part", () => server.use(http.get("*/api/catalogue/desk/:id", () => refuse(404)))],
  ["has a property only for rent", () => server.use(http.get("*/api/properties/:id", () => HttpResponse.json({ data: { ...flat, purpose: "rent" } })))],
])("is the form of the site for an account that %s", async (_who, change) => {
  change();
  renderAs(<Form />, { site_enabled: true });
  expect(await screen.findByRole("textbox", { name: "Título no site" })).toBeInTheDocument();
  expect(screen.queryByText(/^Etapa/)).not.toBeInTheDocument();
});

describe("under a form that is open", () => {
  const typed = "Casa clara";
  const isDraft = (path: string) => path === `/api/catalogue/desk/${flat.id}`;

  function OpenForm() {
    const client = useQueryClient();
    const turnOff = () => client.setQueryData<object>(currentUserKey, (user) => ({ ...user, catalogue_enabled: false }));
    return (
      <>
        <CatalogueWatch />
        <Form />
        <button onClick={() => void client.refetchQueries({ queryKey: deskDraftKey(flat.id) })}>Ler de novo</button>
        <button onClick={turnOff}>Desligar o catálogo</button>
      </>
    );
  }

  async function typeIn(name: string) {
    renderAs(<OpenForm />, { site_enabled: true });
    const title = await screen.findByRole("textbox", { name });
    await userEvent.clear(title);
    await userEvent.type(title, typed);
  }

  it("keeps what was typed when the account no longer takes part", async () => {
    await typeIn("Título");
    server.use(http.get("*/api/catalogue/desk/:id", () => refuse(404)));
    await userEvent.click(screen.getByRole("button", { name: "Ler de novo" }));
    expect(await screen.findByText("Não foi possível atualizar este imóvel.")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Título" })).toHaveValue(typed);
  });

  it("keeps what was typed when the catalogue is turned off", async () => {
    await typeIn("Título");
    await userEvent.click(screen.getByRole("button", { name: "Desligar o catálogo" }));
    expect(screen.getByRole("textbox", { name: "Título" })).toHaveValue(typed);
  });

  it("keeps what was typed in the form of the site while the catalogue is asked again", async () => {
    server.use(http.get("*/api/catalogue/desk/:id", () => refuse(404)));
    await typeIn("Título no site");
    await userEvent.click(screen.getByRole("button", { name: "Ler de novo" }));
    await waitFor(() => expect(asked.filter(isDraft)).toHaveLength(2));
    expect(screen.getByRole("textbox", { name: "Título no site" })).toHaveValue(typed);
  });
});
