import { useMutation } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

export function useSignIn() {
  return useMutation({
    mutationFn: async (body: components["schemas"]["SignInBody"]) => {
      const { data, error, response } = await api.POST("/api/sign-in", { body });
      if (!data) throw new ApiError(response, error);
      return data.data.status;
    },
  });
}
