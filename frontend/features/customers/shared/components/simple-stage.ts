import type { Stage } from "../api/use-stages";

export type SimpleStage = NonNullable<Stage["simple_stage"]>;

// What the captor of a property reads of the deals of others: never the names of the board.
export const simpleStageLabels: Record<SimpleStage, string> = {
  received: "Recebida",
  in_contact: "Em contato",
  visit: "Visita",
  proposal: "Proposta",
  documentation: "Documentação",
  closed: "Fechado",
  not_advanced: "Não avançou",
};
