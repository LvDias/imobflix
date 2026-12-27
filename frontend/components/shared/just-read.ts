import type { UseQueryResult } from "@tanstack/react-query";

// What is read before the blocks that show it are drawn: they do not read it again when they come.
export const justRead = { staleTime: 2_000 };

// A reading that failed once is waited for no more, even while it is tried again, also by a block that comes later. Nor is one
// that this person may not do.
type Reading = Pick<UseQueryResult, "errorUpdateCount" | "failureCount" | "fetchStatus" | "isPending">;
export const isAwaited = ({ errorUpdateCount, failureCount, fetchStatus, isPending }: Reading) =>
  isPending && errorUpdateCount === 0 && failureCount === 0 && fetchStatus !== "idle";
