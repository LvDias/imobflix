import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { beforeEach, expect, it, vi } from "vitest";
import { Toaster } from "@/components/ui/sonner";
import { member, renderSignedIn, sendFilesNatively, serveMembers } from "@/features/customers/shared/components/test-support";
import type { components } from "@/lib/api/schema";
import { server } from "@/test/server";
import "@/test/nothing-seen";
import { ContactPage } from "./contact-page";
import { bia, list, refuse, serveRecord } from "./test-support";
import { openRowsWhenShown } from "@/features/customers/shared/components/open-rows";

vi.mock("next/navigation", () => ({ useRouter: () => ({ replace: vi.fn() }) }));

const broker = ["customer:read", "customer:write", "customer:document"];
const owner = [...broker, "customer:manage"];
const contact: components["schemas"]["ContactDto"] = {
  ...bia,
  origin: { ownership: "broker", owner_id: "caio", assignee_id: "caio", changed_by_others: [], repeated: [] },
};
const only = "Quem trouxe este cliente preencheu este dado. Só essa pessoa pode apagar; você pode corrigir.";
let sent: string[];
let open: unknown[];

beforeEach(async () => {
  await sendFilesNatively();
  Element.prototype.scrollIntoView = vi.fn();
  sent = [];
  open = [];
  serveMembers([{ ...member("ana", "Ana Exemplo", true), role: "owner" }, member("caio", "Caio Teste")]);
  serveRecord(() => contact);
  server.use(
    http.get("*/api/erasure-requests", ({ request }) => list(request.url.includes("status=open") ? open : [])),
    http.patch("*/api/contacts/:id", () => refuse(409, only, null, "refused")),
    http.get("*/api/contacts/:id/anonymize", () =>
      HttpResponse.json({ data: { contest_until: "2027-01-03", rentals: [], erased_rental_files: [], leaving_units: [], deals_with_other_people: [], properties: [], kept_property_files: [], kept_property_photos: [], erased_property_authorizations: [], kept_property_authorizations: [], arrived_from: [] } }),
    ),
    http.post("*/api/contacts/:id/erasure-requests", async ({ request }) => {
      sent.push(await request.text());
      return HttpResponse.json({ data: { id: "novo" } }, { status: 201 });
    }),
    http.get("*/api/contact-documents", () =>
      HttpResponse.json({
        data: [
          {
            id: "arquivo",
            kind: "contract",
            file_name: "contrato.pdf",
            content_type: "application/pdf",
            size_bytes: 1000,
            created_at: "2026-12-01T15:00:00Z",
            contact_id: bia.id,
          },
        ],
      }),
    ),
    http.delete("*/api/contact-documents/:id", () => refuse(409, "Só essa pessoa pode remover.", null, "refused")),
  );
});

const show = (permissions = owner) =>
  (openRowsWhenShown(), renderSignedIn(
    <>
      <ContactPage id={bia.id} />
      <Toaster />
    </>,
    permissions,
    "agency",
  ));
const press = async (name: string | RegExp) => userEvent.click(await screen.findByRole("button", { name }));
const emptyProfession = async () => {
  await press("Editar Sobre a pessoa");
  await userEvent.clear(await screen.findByRole("textbox", { name: /^Profissão/ }));
  await press("Salvar");
  await screen.findByText(only);
};
const send = async () => {
  await userEvent.type(await screen.findByRole("textbox", { name: "Motivo" }), "Pediu por e-mail");
  await userEvent.type(screen.getByLabelText("Senha atual"), "senha inventada");
  await press("Enviar pedido");
  await waitFor(() => expect(sent).toHaveLength(1));
};

it("asks to erase only the data that was emptied", async () => {
  show();
  await emptyProfession();
  expect(screen.getAllByRole("button", { name: /^Pedir para apagar/ })).toHaveLength(1);
  await press("Pedir para apagar profissão");
  const sheet = await screen.findByRole("dialog", { name: "Pedir para apagar dados" });
  expect(await within(sheet).findByText(/profissão de Bia Inventada. O resto do cadastro continua/)).toBeInTheDocument();
  await waitFor(() => expect(within(sheet).getByRole("heading", { name: "Pedir para apagar dados" })).toHaveFocus());
  await send();
  expect(sent[0]).toMatch(/name="block"\s+profession/);
});

it("asks before losing what else was changed in the section", async () => {
  show();
  await press("Editar Sobre a pessoa");
  await userEvent.selectOptions(await screen.findByLabelText(/^Estado civil/), "Solteiro(a)");
  await userEvent.clear(screen.getByRole("textbox", { name: /^Profissão/ }));
  await press("Salvar");
  await press("Pedir para apagar profissão");
  expect(await screen.findByRole("alertdialog", { name: "Descartar as outras mudanças?" })).toBeInTheDocument();
  await press("Continuar editando");
  expect(await screen.findByLabelText(/^Estado civil/)).toHaveDisplayValue("Solteiro(a)");
  await press("Pedir para apagar profissão");
  await press("Descartar e pedir");
  const sheet = await screen.findByRole("dialog", { name: "Pedir para apagar dados" });
  await waitFor(() => expect(within(sheet).getByRole("heading", { name: "Pedir para apagar dados" })).toHaveFocus());
});

it("offers nothing to a broker, nor what was already asked", async () => {
  const { unmount } = show(broker);
  await emptyProfession();
  expect(screen.queryByRole("button", { name: /^Pedir para apagar/ })).not.toBeInTheDocument();
  unmount();
  open = [
    {
      id: "1",
      status: "open",
      contact_id: bia.id,
      block: "profession",
      broker_id: "caio",
      requested_by_id: "ana",
      created_at: "2026-12-29T15:00:00Z",
      contest_until: "2027-01-03",
    },
  ];
  show();
  await screen.findByRole("heading", { name: "Pedido para apagar profissão" });
  await emptyProfession();
  expect(screen.queryByRole("button", { name: /^Pedir para apagar/ })).not.toBeInTheDocument();
});

it("asks to erase a file that only its sender may remove", async () => {
  show();
  await press("Remover contrato.pdf");
  await press("Remover");
  const refusal = await screen.findByText("Só essa pessoa pode remover.");
  await waitFor(() => expect(refusal.closest("[tabindex]")).toHaveFocus());
  await press("Pedir para apagar um arquivo (Contrato)");
  await send();
  expect(sent[0]).toMatch(/name="document_id"\s+arquivo/);
});

it("opens the closed row of the files for a removal that is refused", async () => {
  let answer = () => {};
  const held = new Promise<void>((resolve) => (answer = resolve));
  server.use(
    http.delete("*/api/contact-documents/:id", async () => {
      await held;
      return refuse(409, "Só essa pessoa pode remover.", null, "refused");
    }),
  );
  show();
  await press("Remover contrato.pdf");
  await press("Remover");
  const row = screen.getByRole("button", { name: /^Arquivos/ });
  await userEvent.click(row);
  answer();

  expect(await screen.findByText("Só essa pessoa pode remover.")).toBeVisible();
  expect(row).toHaveAttribute("aria-expanded", "true");
});
