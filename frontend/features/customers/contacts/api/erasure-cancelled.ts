import { readWhole, wholePage } from "@/features/customers/shared/api/pages";
import type { ErasureRequest } from "@/features/customers/shared/api/use-erasures";
import { api, ApiError } from "@/lib/api/client";

// Whether a person cancelled it. The system also cancels, when the customer was erased another way, and then it cannot be
// said that nothing was erased.
export async function isCancelled({ id, contact_id }: ErasureRequest, signal: AbortSignal) {
  const cancelled = await readWhole(async (page) => {
    const { data, error, response } = await api.GET("/api/erasure-requests", {
      params: { query: { contact_id, status: "cancelled", page, per_page: wholePage } },
      signal,
    });
    if (!data) throw new ApiError(response, error);
    return data;
  });
  return cancelled.some((request) => request.id === id && request.closed_by_id);
}
