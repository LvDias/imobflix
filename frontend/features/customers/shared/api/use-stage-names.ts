import { useQuery } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";

export function useStageNames() {
  return useQuery({
    queryKey: ["customers", "stages"],
    queryFn: async ({ signal }) => {
      const { data, error, response } = await api.GET("/api/stages", { signal });
      if (!data) throw new ApiError(response, error);
      return data.data;
    },
    select: (stages) => new Map(stages.map(({ id, name }) => [id, name])),
  });
}
