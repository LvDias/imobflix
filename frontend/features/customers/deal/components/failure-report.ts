import { toast } from "sonner";
import { failureText } from "@/components/shared/failure-text";
import { ApiError } from "@/lib/api/client";
import { useDealWrites } from "../api/use-deal";

const changedByOthers = "Este negócio foi alterado por outra pessoa. A página já mostra a versão atual.";

export const isRefused = (error: unknown): error is ApiError =>
  error instanceof ApiError && error.status === 409 && error.detail?.code === "refused";

export function useFailureReport(dealId: string) {
  const { reload } = useDealWrites(dealId);
  return async (error: unknown) => {
    if (!(error instanceof ApiError) || ![404, 409].includes(error.status)) {
      if (error instanceof Error) toast.error(failureText(error));
      return;
    }
    await reload().catch(() => {});
    if (error.status === 409) toast.error((isRefused(error) && error.detail?.message) || changedByOthers);
  };
}
