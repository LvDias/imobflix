import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { ReceivedRequest, SentRequest } from "../api/use-requests";
import { received, sent } from "./test-support";
import { receivedText, sentText } from "./words";

beforeEach(() => void vi.useFakeTimers({ now: new Date("2027-01-10T15:00:00Z") }));
afterEach(() => void vi.useRealTimers());

const day = "2027-01-10T12:00:00Z";
const expires_at = "2027-01-03T17:05:00Z";

it.each<[Partial<ReceivedRequest>, string]>([
  [{ expires_at: "2027-01-12T17:05:00Z" }, "Esperando a sua resposta até 12/01/2027"],
  // The date passed, and the routine did not write it yet.
  [{ expires_at }, "Venceu sem resposta em 03/01/2027"],
  [{ status: "cancelled", end_cause: "date", expires_at, ended_at: day }, "Venceu sem resposta em 03/01/2027"],
  [{ status: "released", released_until: "2027-01-10" }, "Liberado até 10/01/2027"],
  [{ status: "released", released_until: "2027-01-09" }, "Acesso encerrado em 09/01/2027"],
  [{ status: "ended", end_cause: "date", released_until: "2027-01-09", ended_at: day }, "Acesso encerrado em 09/01/2027"],
  [{ status: "ended", end_cause: "captor", released_until: "2027-01-26", ended_at: day }, "Acesso encerrado em 10/01/2027"],
  [{ status: "refused", answered_at: "2026-12-28T12:00:00Z" }, "Você não liberou em 28/12/2026"],
  [{ status: "withdrawn", ended_at: day }, "Retirado por quem pediu"],
  [{ status: "cancelled", end_cause: "offer_closed", ended_at: day }, "Cancelado em 10/01/2027: o imóvel saiu do catálogo"],
  [{ status: "ended", end_cause: "authorization_or_owner", ended_at: day }, "Acesso encerrado em 10/01/2027: a autorização ou o proprietário mudou"],
  [{ status: "ended", end_cause: "address", ended_at: day }, "Acesso encerrado em 10/01/2027: o endereço do imóvel mudou"],
  [{ status: "ended", end_cause: "audience", ended_at: day }, "Acesso encerrado em 10/01/2027: você tirou este corretor de Quem vê"],
  [{ status: "cancelled", end_cause: "participation", ended_at: day }, "Cancelado em 10/01/2027: uma das contas deixou de participar do catálogo"],
  [{ status: "ended", end_cause: "restore", ended_at: day }, "Acesso encerrado: o Imobflix voltou a uma cópia de segurança"],
])("who captured reads the true cause: %o", (request, text) => {
  expect(receivedText(received(request))).toBe(text);
});

it.each<[Partial<SentRequest>, string]>([
  [{ expires_at: "2027-01-12T17:05:00Z" }, "Pedido enviado em 27/12/2026. Vale até 12/01/2027."],
  [{ expires_at }, "Seu pedido venceu sem resposta."],
  [{ status: "released", released_until: "2027-01-26" }, "Endereço liberado para você até 26/01/2027."],
  [
    { status: "refused", answered_at: "2026-12-28T12:00:00Z", can_ask_again_on: "2027-01-04" },
    "Não liberado em 28/12/2026. Você pode pedir de novo a partir de 04/01/2027.",
  ],
  [{ status: "cancelled", ended_at: day }, "Seu pedido foi cancelado em 10/01/2027."],
  [{ status: "ended", ended_at: day }, "Seu acesso ao endereço terminou em 10/01/2027."],
  [
    { status: "cancelled", end_cause: "restore", ended_at: day },
    "O Imobflix voltou a uma cópia de segurança e cancelou os pedidos. Se ainda precisar, peça de novo.",
  ],
])("who asked never reads why: %o", (request, text) => {
  expect(sentText(sent(request))).toBe(text);
});
