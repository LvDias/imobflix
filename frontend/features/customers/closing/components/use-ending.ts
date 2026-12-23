import { useState } from "react";
import { toast } from "sonner";
import { ApiError } from "@/lib/api/client";
import { useClosingWrites } from "../api/use-closing";

export const changedByOthers = "Este negócio foi alterado por outra pessoa.";

function lastWord(error: unknown, forbidden: string | undefined) {
  if (!(error instanceof ApiError)) return;
  if (error.status === 404) return "Este negócio foi removido.";
  if (error.status === 403) return forbidden;
  if (error.status === 409 && error.detail?.code === "refused") return error.detail.message;
}

export function useEnding({
  dealId,
  forbidden,
  onFinished,
}: {
  dealId: string;
  forbidden?: string;
  onFinished: () => void;
}) {
  const { refresh } = useClosingWrites(dealId);
  const [failure, setFailure] = useState<Error>();

  return {
    failure,
    async attempt<Result>(request: () => Promise<Result>, showsInField: (error: unknown) => boolean = () => false) {
      setFailure(undefined);
      try {
        return await request();
      } catch (error) {
        const reason = lastWord(error, forbidden);
        if (reason) {
          await refresh();
          toast.error(reason);
          onFinished();
        } else if (!showsInField(error) && error instanceof Error) {
          setFailure(error);
        }
      }
    },
    async finish(text: string) {
      await refresh();
      toast.success(text);
      onFinished();
    },
  };
}
