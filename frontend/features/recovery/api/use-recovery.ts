import { useMutation } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

export function useRequestRecovery() {
  return useMutation({
    networkMode: "always",
    gcTime: 0,
    mutationFn: async (email: string) => {
      const { error, response } = await api.POST("/api/password-recoveries", { body: { email } });
      if (!response.ok) throw new ApiError(response, error);
    },
  });
}

export function useResetPassword() {
  return useMutation({
    networkMode: "always",
    gcTime: 0,
    mutationFn: async (body: components["schemas"]["ResetPasswordBody"]) => {
      const { error, response } = await api.POST("/api/password-resets", { body });
      if (!response.ok) throw new ApiError(response, error);
    },
  });
}
