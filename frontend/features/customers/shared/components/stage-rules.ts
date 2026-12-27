import type { Stage } from "../api/use-stages";
import { isRental } from "./history-text";

export type Ending = "close" | "lose" | "reopen";
export type Passage = { kind: "move" } | { kind: Ending } | { kind: "refused"; reason: string };

export const isOpenStage = ({ kind }: Pick<Stage, "kind">) => kind !== "closed" && kind !== "lost";

export const closingForbidden = "Só quem cuida do fechamento pode fechar negócios. Peça ao titular da conta.";
export const reopeningForbidden = "Só quem cuida do fechamento pode reabrir negócios. Peça ao titular da conta.";

export function passage(from: Stage, to: Stage, canClose: boolean): Passage {
  if (from.id === to.id) return { kind: "move" };
  if (isRental(from) !== isRental(to)) return { kind: "refused", reason: "Um negócio não muda de funil." };
  if (from.kind === "closed") {
    if (to.kind === "lost") return { kind: "refused", reason: "Reabra o negócio antes de marcar como perdido." };
    return canClose ? { kind: "reopen" } : { kind: "refused", reason: reopeningForbidden };
  }
  if (to.kind === "closed") {
    if (from.kind === "lost") {
      return { kind: "refused", reason: "Volte o negócio para uma etapa aberta antes de fechar." };
    }
    return canClose ? { kind: "close" } : { kind: "refused", reason: closingForbidden };
  }
  return { kind: to.kind === "lost" ? "lose" : "move" };
}
