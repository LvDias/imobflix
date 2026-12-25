import { useQuery } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { keptForReturn } from "@/components/shared/kept-for-return";

export type Stage = components["schemas"]["StageDto"];

export const stagesKey = ["customers", "stages"];

export function useStages() {
  return useQuery({
    ...keptForReturn,
    queryKey: stagesKey,
    queryFn: async ({ signal }) => {
      const { data, error, response } = await api.GET("/api/stages", { signal });
      if (!data) throw new ApiError(response, error);
      return data.data;
    },
  });
}
