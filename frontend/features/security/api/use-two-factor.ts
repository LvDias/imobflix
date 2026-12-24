import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { securityFormKey } from "./use-security";

type Schemas = components["schemas"];
export type TwoFactor = Schemas["TwoFactorDto"];
export type TwoFactorSetup = Schemas["TwoFactorSetupDto"];

export const twoFactorKey = ["two-factor"];
const formOptions = { mutationKey: securityFormKey, networkMode: "always", gcTime: 0 } as const;

export function useTwoFactor() {
  return useQuery({
    queryKey: twoFactorKey,
    networkMode: "always",
    queryFn: async () => {
      const { data, error, response } = await api.GET("/api/two-factor");
      if (!data) throw new ApiError(response, error);
      return data.data;
    },
  });
}

export function useStartTwoFactor() {
  return useMutation({
    ...formOptions,
    mutationFn: async (current_password: string) => {
      const { data, error, response } = await api.POST("/api/two-factor", { body: { current_password } });
      if (!data) throw new ApiError(response, error);
      return data.data;
    },
  });
}

export function useConfirmTwoFactor(onCodes: (codes: string[]) => void) {
  const queryClient = useQueryClient();
  return useMutation({
    ...formOptions,
    mutationFn: async (code: string) => {
      const { data, error, response } = await api.POST("/api/two-factor/confirm", { body: { code } });
      if (!data) throw new ApiError(response, error);
      return data.data.recovery_codes;
    },
    onSuccess: async (codes) => {
      onCodes(codes);
      await queryClient.cancelQueries({ queryKey: twoFactorKey });
      queryClient.setQueryData<TwoFactor>(twoFactorKey, { enabled: true, recovery_codes_left: codes.length });
    },
  });
}

export function useDisableTwoFactor() {
  const queryClient = useQueryClient();
  return useMutation({
    ...formOptions,
    mutationFn: async (body: Schemas["DisableTwoFactorBody"]) => {
      const { data, error, response } = await api.POST("/api/two-factor/disable", { body });
      if (!data) throw new ApiError(response, error);
      return data.data;
    },
    onSuccess: async (status) => {
      await queryClient.cancelQueries({ queryKey: twoFactorKey });
      queryClient.setQueryData<TwoFactor>(twoFactorKey, status);
    },
  });
}
