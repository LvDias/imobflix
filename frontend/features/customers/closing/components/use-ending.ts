import { useRef, useState } from "react";
import { flushSync } from "react-dom";
import { toast, type ExternalToast } from "sonner";
import { failureText } from "@/components/shared/failure-text";
import { ApiError } from "@/lib/api/client";
import { forgetDelivered } from "@/features/customers/shared/api/erasure";
import type { components } from "@/lib/api/schema";
import { useClosingWrites } from "../api/use-closing";

export const changedByOthers = "Este negócio foi alterado por outra pessoa.";

export const inClosedSheet = (element: HTMLElement | null) =>
  !element || element.closest("[data-state=closed]") !== null;

export const lateFailureText = (error: Error, staleText: string) =>
  error instanceof ApiError && error.status === 409 ? staleText : failureText(error);

function lastWord(error: unknown, forbidden: string | undefined) {
  if (!(error instanceof ApiError)) return;
  if (error.status === 404) return "Este negócio foi removido.";
  if (error.status === 403) return forbidden;
  if (error.status === 409 && error.detail?.code === "refused") return error.detail.message;
}

type Finish = ExternalToast & { hasLeft?: boolean; hold?: components["schemas"]["DealHoldDto"] | null };

export function useEnding({
  dealId,
  forbidden,
  undone,
  rootRef,
  onFinished,
}: {
  dealId: string;
  forbidden?: string;
  undone: string;
  rootRef: React.RefObject<HTMLElement | null>;
  onFinished: (hasLeft?: boolean) => void;
}) {
  const { refresh } = useClosingWrites(dealId);
  const [failure, setFailure] = useState<Error>();
  const finished = useRef(false);
  const [isDelivered, setDelivered] = useState(false);

  async function leave(hasLeft = false) {
    finished.current = true;
    await refresh(hasLeft);
  }

  return {
    failure,
    isDelivered,
    async attempt<Result>(request: () => Promise<Result>, showsInField: (error: unknown) => boolean = () => false) {
      if (finished.current) return;
      setFailure(undefined);
      try {
        return await request();
      } catch (error) {
        const reason = lastWord(error, forbidden);
        if (reason) {
          await leave();
          toast.error(reason);
          onFinished();
        } else if (inClosedSheet(rootRef.current)) {
          await leave();
          if (error instanceof Error) toast.error(lateFailureText(error, `${undone}: outra pessoa o alterou antes.`));
        } else if (!showsInField(error) && error instanceof Error) {
          setFailure(error);
        }
      }
    },
    async finish(text: string, { hasLeft = false, hold, ...options }: Finish = {}) {
      if (hold?.customer_leaves) {
        const onDealPage = window.location.pathname === `/negocios/${dealId}`;
        const isClosed = inClosedSheet(rootRef.current);
        finished.current = true;
        // Nothing typed is left to lose: the browser must not ask before the page is replaced.
        flushSync(() => setDelivered(true));
        const here = window.location.pathname + window.location.search;
        const path = hasLeft && onDealPage ? "/negocios" : isClosed ? undefined : here;
        forgetDelivered(dealId, hold, text, path);
        return;
      }
      await leave(hasLeft);
      toast.success(text, options);
      onFinished(hasLeft);
    },
  };
}
