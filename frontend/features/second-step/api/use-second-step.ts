import { useMutation } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";

export function useSecondStep() {
  return useMutation({
    networkMode: "always",
    gcTime: 0,
    mutationFn: async (code: string) => {
      const { data, error, response } = await api.POST("/api/sign-in/second-step", { body: { code } });
      if (!data) throw new ApiError(response, error);
      return data.data.recovery_codes_left;
    },
  });
}
