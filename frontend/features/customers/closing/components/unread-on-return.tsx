import type { UseQueryResult } from "@tanstack/react-query";
import { focusOnMount } from "@/components/shared/failure-text";
import { FormAlert, QuietAlert } from "@/components/shared/form-alert";
import { WithoutNetwork } from "@/components/shared/offline-notice";
import { LoadFailure } from "@/features/customers/shared/components/load-failure";
import type { ChangeOnReturn } from "../api/use-read-on-return";
import { useIsWaitingForNetwork } from "@/features/customers/shared/components/refresh-notice";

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
      Não foi possível atualizar os dados. Tente de novo para continuar.
    </LoadFailure>
  );
}

const hasChanged = "Este negócio mudou enquanto você estava em outra página.";
export const changedOnReturn = `${hasChanged} Confira antes de continuar.`;
export const changedUnderTyping = `${hasChanged} O que você digitou continua aqui; os outros campos mostram os valores novos. Confira antes de continuar.`;

export function ChangedOnReturn({ change }: { change: ChangeOnReturn | undefined }) {
  return (
    <>
      <QuietAlert>{!change?.takesFocus && change?.text}</QuietAlert>
      {change?.takesFocus && (
        <div ref={focusOnMount} tabIndex={-1}>
          <FormAlert>{change.text}</FormAlert>
        </div>
      )}
    </>
  );
}
