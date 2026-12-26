import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { ErasureRequest } from "@/features/customers/shared/api/use-erasures";
import { member, renderSignedIn, serveMembers } from "@/features/customers/shared/components/test-support";
import { server } from "@/test/server";
import { ContactPage } from "./contact-page";
import { bia, list, refuse, serveRecord } from "./test-support";
import { openRowsWhenShown } from "@/features/customers/shared/components/open-rows";

vi.mock("next/navigation", () => ({ useRouter: () => ({ replace: vi.fn() }) }));

const request: ErasureRequest = {
  id: "1",
  status: "open",
  contact_id: bia.id,
  contact_name: bia.name,
  is_contact_removed: false,
  is_only_agency_copy: false,
  broker_id: "caio",
  requested_by_id: "ana",
  reason: "Pediu por e-mail",
  created_at: "2026-12-29T15:00:00Z",
  contest_until: "2027-01-03",
  can_contest: true,
  can_attach: false,
  attach_needs_password: false,
  can_cancel: false,
  can_open_document: false,
  can_answer_closing: false,
  closings: [],
  is_late: false,
  nobody_can_answer: false,
  waits_for_answer: false,
  waits_for_property_copy: false,
};
let rows: ErasureRequest[];
let asked: string[];

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"], now: new Date("2027-01-02T12:00:00-03:00") });
  rows = [request];
  asked = [];
  serveMembers([{ ...member("ana", "Ana Exemplo"), role: "owner" }, member("caio", "Caio Teste", true)]);
  serveRecord();
  server.use(
    http.get("*/api/erasure-requests", ({ request: { url } }) => {
      asked.push(new URL(url).search);
      return list(rows);
    }),
  );
});
afterEach(() => vi.useRealTimers());

const open = (kind: "agency" | "individual" = "agency") =>
  (openRowsWhenShown(), renderSignedIn(<ContactPage id={bia.id} />, ["customer:read", "customer:write"], kind));
const notice = async (name: string) => {
  const heading = await screen.findByRole("heading", { level: 2, name });
  return heading.closest("[role=note]") as HTMLElement;
};

it("says at the top of the record what will be erased and until when, one notice for each request", async () => {
  rows = [request, { ...request, id: "2", block: "rg", can_contest: false, retained_until: "2031-12-22" }];
  open();
  const whole = await notice("Pedido para apagar todos os dados do cliente");
  await waitFor(() => expect(whole).toHaveTextContent("Ana Exemplo pediu em 29/12/2026."));
  expect(whole).toHaveTextContent(/pediu em .* contestar até o fim do dia .*Motivo: Pediu por e-mail/);
  await waitFor(() => expect(whole).toHaveTextContent("Você pode contestar até o fim do dia 03/01/2027."));
  const one = await notice("Pedido para apagar RG");
  expect(one).toHaveTextContent("a partir de 22/12/2031");
  expect(within(one).queryByRole("button")).not.toBeInTheDocument();
  expect(asked).toEqual([`?contact_id=${bia.id}&status=open&page=1&per_page=20`]);
});

it("contests from the record and lands on the notice", async () => {
  server.use(
    http.post("*/api/erasure-requests/1/contest", () => {
      rows = [{ ...request, can_contest: false, contested_at: "2027-01-02T15:00:00Z", attach_until: "2027-01-13" }];
      return new HttpResponse(null, { status: 204 });
    }),
  );
  open();
  const whole = await notice("Pedido para apagar todos os dados do cliente");
  await userEvent.click(within(whole).getByRole("button", { name: "Contestar" }));
  await screen.findByRole("button", { name: "Enviar contestação" });
  await userEvent.type(screen.getByRole("textbox", { name: "Motivo da contestação" }), "Ainda atendo");
  await userEvent.click(screen.getByRole("button", { name: "Enviar contestação" }));
  await waitFor(() => expect(within(whole).getByRole("heading")).toHaveFocus());
  expect(whole).toHaveTextContent("Você contestou em 02/01/2027.");
  expect(within(whole).queryByRole("button", { name: "Contestar" })).not.toBeInTheDocument();
});

it("does not fail in silence", async () => {
  server.use(http.get("*/api/erasure-requests", () => refuse(422), { once: true }));
  open();
  const failure = await screen.findByText(/Não foi possível verificar se há pedidos para apagar dados deste cliente/);
  await userEvent.click(within(failure).getByRole("button", { name: "Tentar novamente" }));
  expect(await notice("Pedido para apagar todos os dados do cliente")).toBeInTheDocument();
  expect(failure).not.toBeInTheDocument();
});

it("asks nothing in an individual account", async () => {
  open("individual");
  await screen.findByRole("region", { name: "Contato" });
  expect(asked).toEqual([]);
  expect(screen.queryByText(/Pedido para apagar/)).not.toBeInTheDocument();
});
