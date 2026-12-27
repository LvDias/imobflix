import { http, HttpResponse } from "msw";
import { useRef } from "react";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, it } from "vitest";
import {
  checkLabel,
  draft as deskDraft,
  nextStep,
  refuse,
  renderAs,
  serveDesk,
} from "@/features/catalogue/offer/components/test-support";
import { flat } from "@/features/properties/shared/test-support";
import { server } from "@/test/server";
import { ListingForm } from "./listing-form";
import { draft } from "./test-support";

const Preview = () => <p>Prévia</p>;

function Form() {
  const titleRef = useRef<HTMLHeadingElement>(null);
  return (
    <>
      <h2 ref={titleRef} tabIndex={-1}>
        Conferir
      </h2>
      <ListingForm id={flat.id} titleRef={titleRef} onSaved={() => {}} Preview={Preview} />
    </>
  );
}

let asked: string[];
beforeEach(() => {
  asked = [];
  server.events.on("request:start", ({ request }) => void asked.push(new URL(request.url).pathname));
  serveDesk({ opened: deskDraft({ audience: null, offer_id: null, is_shown: false, is_on_site: true, holds: ["partners_not_confirmed"] }) });
  server.use(http.get("*/api/site/listings/:id", () => HttpResponse.json({ data: draft({ new_photos: 2 }) })));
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

it("keeps out of the catalogue one that is only on the site, until somebody marks it", async () => {
  renderAs(<Form />, { site_enabled: true });
  await userEvent.click(await screen.findByRole("checkbox", { name: checkLabel }));
  // What the site knows of the last check is still told.
  expect(screen.getByText(/2 fotos novas não estão no site\./)).toBeInTheDocument();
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
