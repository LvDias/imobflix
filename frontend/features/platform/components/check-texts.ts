import { businessDate, formatDay } from "@/components/shared/business-date";
import { formatDateTime } from "@/components/shared/date-time";
import { localDateTime } from "@/components/shared/dates";
import { ApiError } from "@/lib/api/client";
import type { CheckRow } from "../api/use-checks";

const typeLabels: Record<string, string> = {
  individual: "Pessoa física",
  company: "Pessoa jurídica",
  secondary: "Secundária",
};
export const typeOf = (type: string) => typeLabels[type] ?? type;
export const creciOf = ({ creci_state, creci_number }: Pick<CheckRow, "creci_state" | "creci_number">) =>
  `CRECI-${creci_state} ${creci_number}`;

/** The day in São Paulo of an instant, as people read it. */
export const dayOf = (instant?: string | null) => (instant ? formatDay(localDateTime(instant).date) : "");

const daysSince = (date: string) => Math.round((Date.parse(businessDate()) - Date.parse(date)) / 86_400_000);
const daysAgo = (days: number) => `há ${days} ${days === 1 ? "dia" : "dias"}`;
export const waitingFor = (instant: string) => {
  const days = daysSince(localDateTime(instant).date);
  return days > 0 ? daysAgo(days) : "hoje";
};
export const lateBy = (date?: string | null) => (date && daysSince(date) > 0 ? `Atrasada ${daysAgo(daysSince(date))}` : undefined);

type Moment = Pick<CheckRow, "state" | "asked_at" | "decided_at" | "check_again_on">;

/** How the check of somebody is now, in the title of a case and in a search. */
export function stateText({ state, asked_at, decided_at, check_again_on }: Moment) {
  switch (state) {
    case "waiting":
      return `Pediu em ${asked_at ? formatDateTime(asked_at) : ""}`;
    case "request_changed":
      return `Pediu em ${dayOf(asked_at)}, e os dados mudaram depois`;
    case "checked":
      return `Conferido em ${dayOf(decided_at)}, conferir de novo em ${formatDay(check_again_on ?? "")}`;
    case "refused":
      return `Recusado em ${dayOf(decided_at)}`;
    case "suspended":
      return `Suspenso em ${dayOf(decided_at)}`;
    default:
      return "Dados mudaram depois da conferência";
  }
}

// The broker reads exactly these: criterion 27 of `docs/product/creci-review.md`.
export const reasonTexts: Record<string, string> = {
  card_unreadable: "Não conseguimos ler a foto da carteira. Envie outra, sem cortes nem reflexo.",
  registration_differs: "O número, o estado ou o tipo não são os que aparecem na carteira ou no conselho.",
  name_differs: "O nome do perfil não é o que aparece na carteira ou no conselho.",
  not_found: "Não encontramos esta inscrição na consulta do conselho.",
  not_active: "O conselho não mostra esta inscrição como ativa.",
  reported: "Recebemos um aviso e precisamos conferir a sua inscrição.",
};

const common = ["registration_differs", "name_differs", "not_found", "not_active"];
const optionsOf = (reasons: string[]) => [
  ...reasons.map((value) => ({ value, label: reasonTexts[value] ?? value })),
  { value: "other", label: "Outro motivo" },
];
export const reasonOptions = {
  refusal: optionsOf(["card_unreadable", ...common]),
  suspension: optionsOf([...common, "reported"]),
};

export const sourceTexts: Record<string, string> = {
  council_search: "Consulta no site do conselho",
  council_certificate: "Certidão de regularidade",
  council_contact: "Contato com o conselho",
};

/** For a 429, whose limit is of each thing that the team does. */
export function tooMany(what: string, error: ApiError) {
  if (!error.retryAfter) return `${what}. Aguarde um pouco e tente de novo.`;
  const minutes = Math.ceil(error.retryAfter / 60);
  return `${what}. Tente de novo em ${minutes} ${minutes === 1 ? "minuto" : "minutos"}.`;
}

export const tooManyPhotos = (error: ApiError) => tooMany("Muitas fotos abertas em pouco tempo", error);

export const hasStatus = (error: unknown, status: number): error is ApiError =>
  error instanceof ApiError && error.status === status;

export const caseChanged = "Este pedido mudou enquanto você conferia. Recarregue para ver como está.";
export const decisionLost = "Não deu para confirmar se a decisão foi salva. Recarregue antes de repetir.";
