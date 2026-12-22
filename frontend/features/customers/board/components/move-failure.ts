import { failureText } from "@/components/shared/failure-text";
import { ApiError } from "@/lib/api/client";

export const removedDeal = "Este negócio foi removido.";
export const movedByOthers = "Este negócio foi alterado por outra pessoa. O quadro já mostra a versão atual.";

export function isRemoved(error: unknown) {
  return error instanceof ApiError && error.status === 404;
}

export function isStale(error: unknown) {
  return error instanceof ApiError && error.status === 409 && error.detail?.code !== "refused";
}

export function moveFailureText(error: Error) {
  if (isRemoved(error)) return removedDeal;
  if (isStale(error)) return movedByOthers;
  if (error instanceof ApiError && error.status === 409 && error.detail) return error.detail.message;
  if (error instanceof ApiError && error.status < 500) return failureText(error);
  return "Não foi possível mover. Verifique sua conexão e tente de novo.";
}
