import type { UseQueryResult } from "@tanstack/react-query";
import { focusOnMount } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { LoadFailure } from "@/features/customers/shared/components/load-failure";
import { useIsWaitingForNetwork, WithoutNetwork } from "@/features/customers/shared/components/refresh-notice";

// Why the button does not send: the page came back, and what it shows could not be read again.
export function UnreadOnReturn({
  query: { isError, isFetching, isPaused },
  onRetry,
}: {
  query: Pick<UseQueryResult, "isError" | "isFetching" | "isPaused">;
  onRetry: () => void;
}) {
  const isWaiting = useIsWaitingForNetwork(isPaused);
  if (isWaiting) return <WithoutNetwork>Sem conexão. Dá para enviar quando a internet voltar.</WithoutNetwork>;
  if (!isError && !isPaused) return null;
  return (
    <LoadFailure retrying={isFetching} onRetry={onRetry}>
      Não foi possível atualizar os dados. Tente de novo para poder enviar.
    </LoadFailure>
  );
}

export function ChangedOnReturn({ changes }: { changes: number }) {
  if (changes === 0) return null;
  return (
    <div key={changes} ref={focusOnMount} tabIndex={-1}>
      <FormAlert>Este negócio mudou enquanto você estava em outra página. Confira antes de continuar.</FormAlert>
    </div>
  );
}
