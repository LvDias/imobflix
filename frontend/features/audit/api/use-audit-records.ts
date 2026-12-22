import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";

export const auditPerPage = 20;

export function useAuditRecords(page: number) {
  return useQuery({
    queryKey: ["audit-records", page],
    queryFn: async () => {
      const { data, error, response } = await api.GET("/api/audit-records", {
        params: { query: { page, per_page: auditPerPage } },
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    placeholderData: keepPreviousData,
  });
}
