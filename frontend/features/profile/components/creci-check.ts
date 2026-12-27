import { formatDateTime } from "@/components/shared/date-time";
import type { Profile } from "../api/use-profile";
import { creci, identification, type Step } from "./steps";

export type CreciCheck = NonNullable<Profile["creci_check"]>;

export const checkDay = (instant: string) => formatDateTime(instant).split(" ")[0];
export const onCheckDay = ({ since }: CreciCheck) => (since ? ` em ${checkDay(since)}` : "");

export const missingItems: Partial<Record<string, { label: string; step: Step; field: string }>> = {
  full_name: { label: "Nome completo", step: identification, field: "full_name" },
  professional_name: { label: "Nome profissional", step: identification, field: "professional_name" },
  document: { label: "CPF ou CNPJ", step: identification, field: "document" },
  creci_number: { label: "Número do CRECI", step: creci, field: "number" },
  creci_state: { label: "Estado (UF)", step: creci, field: "state" },
  creci_type: { label: "Tipo", step: creci, field: "type" },
  creci_status: { label: "Situação", step: creci, field: "status" },
  creci_card: { label: "Foto da carteira", step: creci, field: "creci_card" },
};

const reasons: Partial<Record<string, string>> = {
  card_unreadable: "Não conseguimos ler a foto da carteira. Envie outra, sem cortes nem reflexo.",
  registration_differs: "O número, o estado ou o tipo não são os que aparecem na carteira ou no conselho.",
  name_differs: "O nome do perfil não é o que aparece na carteira ou no conselho.",
  not_found: "Não encontramos esta inscrição na consulta do conselho.",
  not_active: "O conselho não mostra esta inscrição como ativa.",
  reported: "Recebemos um aviso e precisamos conferir a sua inscrição.",
};

export function reasonText({ reason, message }: Pick<CreciCheck, "reason" | "message">) {
  return reason === "other" ? message : reason && reasons[reason];
}

export type Loss = { title: string; description: string };

// What a change of the data that our team compares, or compared, takes away.
export function lossOf(check: Profile["creci_check"]): Loss | undefined {
  if (check?.state === "waiting") {
    return { title: "Mudar os dados do pedido?", description: "O pedido sai da fila, e você precisa pedir de novo." };
  }
  if (check?.state === "checked") {
    const day = check.since ? ` de ${checkDay(check.since)}` : "";
    return {
      title: "Mudar os dados conferidos?",
      description: `A conferência${day} deixa de valer agora, e o que depende dela sai do ar até uma nova.`,
    };
  }
}
