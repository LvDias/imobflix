"use client";

import { Skeleton } from "@/components/ui/skeleton";
import { useAllMembers } from "../api/use-members";
import { useMemberName } from "../api/use-ownership";
import { LoadFailure } from "./load-failure";

export function MemberName({ id }: { id: string }) {
  const { isPending } = useAllMembers();
  const nameOf = useMemberName();
  if (!isPending) return nameOf(id) ?? <span className="text-muted-foreground">Não carregado</span>;
  return (
    <>
      <span className="sr-only">Carregando…</span>
      <Skeleton aria-hidden className="inline-block h-4 w-32 align-middle" />
    </>
  );
}

// The button leaves with the failure, so the focus goes to the title first.
export function MemberNamesFailure({ focusTitle }: { focusTitle: () => void }) {
  const { isLoadingError, isFetching, refetch } = useAllMembers();
  if (!isLoadingError) return null;
  return (
    <LoadFailure
      retrying={isFetching}
      onRetry={() => {
        focusTitle();
        void refetch();
      }}
    >
      Não foi possível carregar os nomes.
    </LoadFailure>
  );
}
