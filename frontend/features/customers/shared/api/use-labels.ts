import { useQuery } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";
import { keptForReturn } from "@/components/shared/kept-for-return";

export const labelsKey = ["customers", "labels"];

export function useLabels() {
  return useQuery({
    ...keptForReturn,
    queryKey: labelsKey,
    queryFn: async ({ signal }) => {
      const { data, error, response } = await api.GET("/api/labels", { signal });
      if (!data) throw new ApiError(response, error);
      return data.data;
    },
  });
}
