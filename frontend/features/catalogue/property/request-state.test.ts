import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { captor, request } from "../shared/test-support";
import type { SentRequest } from "./api/use-offer";
import { requestState } from "./request-state";

beforeEach(() => void vi.useFakeTimers({ toFake: ["Date"], now: new Date("2027-01-10T15:00:00Z") }));
afterEach(() => void vi.useRealTimers());

const restored = "O Imobflix voltou a uma cópia de segurança e encerrou os pedidos e os acessos.";
const noAnswer = "Seu pedido venceu sem resposta.";
const ended_at = "2027-01-10T14:00:00Z";

const cases: [string, Partial<SentRequest>, string, boolean, string][] = [
  ["withdrawn", { status: "withdrawn" }, "none", true, "Você vê só o bairro. Peça o endereço a Ana Exemplo quando precisar."],
  ["open", { expires_at: "2027-01-12T15:00:00Z" }, "open", false, "Pedido enviado em 27/12/2026. Vale até 12/01/2027."],
  ["open, past its date", { expires_at: "2027-01-03T15:00:00Z" }, "closed", true, noAnswer],
  ["closed by its date", { status: "cancelled", end_cause: "date", ended_at }, "closed", true, noAnswer],
  ["released", { status: "released", released_until: "2027-01-10" }, "released", false, "Endereço liberado para você até 10/01/2027."],
  [
    "released, past its date",
    { status: "released", released_until: "2027-01-09" },
    "closed",
    true,
    "Seu acesso ao endereço terminou em 09/01/2027.",
  ],
  [
    "refused",
    { status: "refused", answered_at: "2027-01-08T15:00:00Z", can_ask_again_on: "2027-01-15" },
    "closed",
    false,
    "Não liberado em 08/01/2027. Você pode pedir de novo a partir de 15/01/2027.",
  ],
  [
    "refused 7 days ago",
    { status: "refused", answered_at: "2027-01-03T15:00:00Z", can_ask_again_on: "2027-01-10" },
    "closed",
    true,
    "Não liberado em 03/01/2027.",
  ],
  ["cancelled, never why", { status: "cancelled", ended_at }, "closed", true, "Seu pedido foi cancelado em 10/01/2027."],
  [
    "ended, never why",
    { status: "ended", ended_at, released_until: "2027-01-20" },
    "closed",
    true,
    "Seu acesso ao endereço terminou em 10/01/2027.",
  ],
  ["cancelled by a restore", { status: "cancelled", end_cause: "restore", ended_at }, "closed", true, restored],
  ["ended by a restore", { status: "ended", end_cause: "restore", ended_at }, "closed", true, restored],
];

it.each(cases)("%s", (_which, data, kind, canAsk, text) => {
  expect(requestState({ captor, request: request(data) })).toEqual({ kind, text, canAsk });
});
