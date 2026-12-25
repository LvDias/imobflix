import { failureText, maybeDone } from "@/components/shared/failure-text";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { ApiError } from "@/lib/api/client";

export const removedDeal = "Este negócio foi removido.";
export const movedElsewhere = "Este negócio mudou em outro lugar. O quadro já mostra a versão atual.";

export function isRemoved(error: unknown) {
  return error instanceof ApiError && error.status === 404;
}

export function isStale(error: unknown) {
  return error instanceof ApiError && error.status === 409 && error.detail?.code !== "refused";
}

export function moveFailureText(error: Error) {
  if (isRemoved(error)) return removedDeal;
  if (isStale(error)) return movedElsewhere;
  // Says nothing of the board: reading it again may fail too.
  return isUnconfirmed(error) ? maybeDone(error, "o negócio foi movido", "confira a etapa antes de repetir") : failureText(error);
}
