import { Circle, CircleCheck, CircleX } from "lucide-react";
import type { components } from "@/lib/api/schema";
import type { Status } from "./status-badge";

export type SimpleStage = components["schemas"]["SimpleStageDto"];

// What the captor of a property reads of the deals of others: never the names of the board.
export const simpleStages: Record<SimpleStage, Status> = {
  received: { label: "Recebida", icon: Circle, tone: "muted" },
  in_contact: { label: "Em contato", icon: Circle, tone: "muted" },
  visit: { label: "Visita", icon: Circle, tone: "muted" },
  proposal: { label: "Proposta", icon: Circle, tone: "muted" },
  documentation: { label: "Documentação", icon: Circle, tone: "muted" },
  closed: { label: "Fechado", icon: CircleCheck, tone: "success" },
  not_advanced: { label: "Não avançou", icon: CircleX, tone: "muted" },
};
