import { useMutation } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

export function useCreateWorkspace() {
  return useMutation({
    mutationFn: async (body: components["schemas"]["CreateWorkspaceBody"]) => {
      const { data, error, response } = await api.POST("/api/workspaces", { body });
      if (!data) throw new ApiError(response, error);
      return data.data;
    },
  });
}
