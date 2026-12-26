import { useMutation, useQueryClient } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { currentUserKey } from "@/lib/session";
import { sessionsKey } from "./use-sessions";

type Schemas = components["schemas"];
export type Channel = "email" | "phone";

export const securityFormKey = ["security-form"];

const formOptions = { mutationKey: securityFormKey, networkMode: "always", gcTime: 0 } as const;

export function useChangePassword() {
  const queryClient = useQueryClient();
  return useMutation({
    ...formOptions,
    mutationFn: async (body: Schemas["ChangePasswordBody"]) => {
      const { error, response } = await api.PUT("/api/password", { body });
      if (!response.ok) throw new ApiError(response, error);
    },
    // Also without an answer: the other sessions may have ended.
    onSettled: () => void queryClient.invalidateQueries({ queryKey: sessionsKey }),
  });
}

export function useStartContactChange(channel: Channel) {
  return useMutation({
    ...formOptions,
    mutationFn: async ({ address, current_password }: { address: string; current_password: string }) => {
      const { data, error, response } =
        channel === "email"
          ? await api.PUT("/api/contact-changes/email", { body: { email: address, current_password } })
          : await api.PUT("/api/contact-changes/phone", { body: { phone: address, current_password } });
      if (!data) throw new ApiError(response, error);
      return data.data;
    },
  });
}

export function useResendContactCode(channel: Channel) {
  return useMutation({
    ...formOptions,
    mutationFn: async () => {
      const { data, error, response } = await api.POST("/api/contact-changes/{channel}/codes", {
        params: { path: { channel } },
      });
      if (!data) throw new ApiError(response, error);
      return data.data;
    },
  });
}

export function useConfirmContactChange(channel: Channel) {
  const queryClient = useQueryClient();
  return useMutation({
    ...formOptions,
    mutationFn: async (code: string) => {
      const { data, error, response } = await api.POST("/api/contact-changes/{channel}/confirm", {
        params: { path: { channel } },
        body: { code },
      });
      if (!data) throw new ApiError(response, error);
      return data.data;
    },
    onSuccess: async (contacts) => {
      await queryClient.cancelQueries({ queryKey: currentUserKey });
      queryClient.setQueryData<Schemas["CurrentUserDto"]>(currentUserKey, (user) => user && { ...user, ...contacts });
    },
    onError: () => void queryClient.invalidateQueries({ queryKey: currentUserKey }),
  });
}
