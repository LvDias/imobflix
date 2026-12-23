import type { UseQueryResult } from "@tanstack/react-query";
import { LoadFailure } from "./load-failure";
import { LoadingRows } from "./loading-rows";

export function RecordBlock<Data>({
  query,
  headingRef,
  children,
}: {
  query: Pick<UseQueryResult<Data>, "data" | "isLoadingError" | "isRefetchError" | "isFetching" | "refetch"> & {
    isFetchNextPageError?: boolean;
  };
  headingRef: React.RefObject<HTMLElement | null>;
  children: (data: Data) => React.ReactNode;
}) {
  const { data, isFetching, isFetchNextPageError, isLoadingError, isRefetchError, refetch } = query;
  const failed = isLoadingError || (isRefetchError && !isFetchNextPageError);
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
          {isLoadingError ? "Não foi possível carregar." : "Não foi possível atualizar."}
        </LoadFailure>
      )}
      {data !== undefined && children(data)}
    </>
  );
}
