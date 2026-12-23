import {
  Archive,
  Ban,
  Bell,
  BellOff,
  CircleAlert,
  CircleCheck,
  CircleDashed,
  Clock,
  Lock,
  TriangleAlert,
} from "lucide-react";
import type { Status } from "@/components/shared/status-badge";

const status = <Name extends string>(states: Record<Name, Status>) => states;

export const entryStatuses = status({
  settled: { label: "Efetivado", icon: CircleCheck, tone: "success" },
  pending: { label: "Aguardando", icon: Clock, tone: "muted" },
  cancelled: { label: "Cancelado", icon: Ban, tone: "muted" },
});

export const invoiceStatuses = status({
  open: { label: "Aberta", icon: CircleDashed, tone: "muted" },
  closed: { label: "Fechada", icon: Lock, tone: "warning" },
  late: { label: "Atrasada", icon: CircleAlert, tone: "destructive" },
  paid: { label: "Paga", icon: CircleCheck, tone: "success" },
});

export const chargeStatuses = status({
  up_to_date: { label: "Em dia", icon: CircleCheck, tone: "success" },
  due: { label: "Avisar", icon: Bell, tone: "warning" },
  late: { label: "Atrasado", icon: CircleAlert, tone: "destructive" },
  inactive: { label: "Desativada", icon: BellOff, tone: "muted" },
  ended: { label: "Encerrada", icon: Archive, tone: "muted" },
});

export const budgetStatuses = status({
  within_limit: { label: "Dentro da meta", icon: CircleCheck, tone: "success" },
  attention: { label: "Atenção", icon: TriangleAlert, tone: "warning" },
  exceeded: { label: "Estourou", icon: CircleAlert, tone: "destructive" },
});
