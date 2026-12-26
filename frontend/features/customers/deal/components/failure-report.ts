import { toast } from "sonner";
import { failureText, maybeDone } from "@/components/shared/failure-text";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { sayDoubt } from "@/components/shared/lasting-notice";
import { ApiError } from "@/lib/api/client";
import { useDealWrites, type Deal } from "../api/use-deal";

const changedElsewhere = "Este negócio mudou em outro lugar.";

export const isRefused = (error: unknown): error is ApiError =>
  error instanceof ApiError && error.status === 409 && error.detail?.code === "refused";

export function useFailureReport(dealId: string) {
  const { reload } = useDealWrites(dealId);
  // Gives back the deal when it was read again. `saysIt`: what was read already tells the caller what happened.
  return async (
    error: unknown,
    {
      what = "a mudança foi feita",
      next = "confira o negócio antes de repetir",
      saysIt,
    }: { what?: string; next?: string; saysIt?: (read: Deal | "gone") => boolean } = {},
  ) => {
    if (!(error instanceof Error)) return undefined;
    const isLost = isUnconfirmed(error);
    const status = error instanceof ApiError ? error.status : undefined;
    if (!isLost && status !== 404 && status !== 409) {
      toast.error(failureText(error));
      return undefined;
    }
    const read = await reload().catch((failure: unknown) =>
      failure instanceof ApiError && failure.status === 404 ? ("gone" as const) : undefined,
    );
    const current = read === "gone" ? undefined : read;
    if (read && saysIt?.(read)) return current;
    if (status === 409) {
      const now = current ? "A página já mostra a versão atual." : "Recarregue a página para ver a versão atual.";
      toast.error((isRefused(error) && error.detail?.message) || `${changedElsewhere} ${now}`);
    }
    // The page of a deal that is gone says so by itself.
    else if (isLost && read !== "gone") sayDoubt(dealId, maybeDone(error, what, next));
    return current;
  };
}
