import type { UseQueryResult } from "@tanstack/react-query";
import { LoadFailure } from "./load-failure";
import { LoadingRows } from "./loading-rows";
import { useRowNote } from "./record-rows";

export function RecordBlock<Data>({
  query,
  headingRef,
  what = "",
  children,
}: {
  query: Pick<UseQueryResult<Data>, "data" | "isLoadingError" | "isRefetchError" | "isFetching" | "refetch"> & {
    isFetchNextPageError?: boolean;
  };
  headingRef: React.RefObject<HTMLElement | null>;
  what?: string;
  children: (data: Data) => React.ReactNode;
}) {
  const { data, isFetching, isFetchNextPageError, isLoadingError, isRefetchError, refetch } = query;
  const failed = isLoadingError || (isRefetchError && !isFetchNextPageError);
  useRowNote(failed && (isLoadingError ? "Não carregou" : "Não atualizou"), true);
  return (
    <>
      {data === undefined && !failed && <LoadingRows />}
      {failed && (
        <LoadFailure
          retrying={isFetching}
          onRetry={() => {
            headingRef.current?.focus();
            void refetch();
          }}
        >
          {`Não foi possível ${isLoadingError ? "carregar" : "atualizar"}${what && ` ${what}`}.`}
        </LoadFailure>
      )}
      {data !== undefined && children(data)}
    </>
  );
}
