import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

export type SignUp = components["schemas"]["SignUpDto"];
export type ChannelStatus = components["schemas"]["ChannelStatusDto"];
export type Channel = "email" | "phone";
export type ChannelAction = { type: "confirm"; code: string } | { type: "resend" } | { type: "change"; phone: string };

const signUpKey = ["sign-up", "current"];

export function useCurrentSignUp() {
  return useQuery({
    queryKey: signUpKey,
    queryFn: async () => {
      const { data, error, response } = await api.GET("/api/sign-ups/current");
      if (!data) throw new ApiError(response, error);
      return data.data;
    },
  });
}

export function useTermsInForce() {
  return useQuery({
    queryKey: ["terms"],
    networkMode: "always",
    queryFn: async () => {
      const { data, response } = await api.GET("/api/terms");
      if (!data) throw new ApiError(response);
      return data.data.version;
    },
  });
}

export function useRefreshSignUp() {
  const queryClient = useQueryClient();
  return () => queryClient.invalidateQueries({ queryKey: signUpKey });
}

export function useCreateSignUp() {
  const queryClient = useQueryClient();
  return useMutation({
    networkMode: "always",
    gcTime: 0,
    mutationFn: async (body: components["schemas"]["CreateSignUpBody"]) => {
      const { data, error, response } = await api.POST("/api/sign-ups", { body });
      if (!data) throw new ApiError(response, error);
      return data.data;
    },
    onSuccess: async (signUp) => {
      await queryClient.cancelQueries({ queryKey: signUpKey });
      queryClient.setQueryData(signUpKey, signUp);
    },
  });
}

function send(channel: Channel, action: ChannelAction) {
  const params = { path: { channel } };
  switch (action.type) {
    case "confirm":
      return api.POST("/api/sign-ups/current/{channel}/confirm", { params, body: { code: action.code } });
    case "resend":
      return api.POST("/api/sign-ups/current/{channel}/codes", { params });
    case "change":
      return api.PUT("/api/sign-ups/current/phone", { body: { phone: action.phone } });
  }
}

export function useChannelAction(channel: Channel) {
  const queryClient = useQueryClient();
  return useMutation({
    networkMode: "always",
    gcTime: 0,
    mutationFn: async (action: ChannelAction) => {
      const { data, error, response } = await send(channel, action);
      if (!data) throw new ApiError(response, error);
      return data.data;
    },
    onSuccess: async (signUp) => {
      await queryClient.cancelQueries({ queryKey: signUpKey });
      queryClient.setQueryData(signUpKey, signUp);
    },
    onSettled: (signUp) => {
      if (!signUp?.completed) void queryClient.invalidateQueries({ queryKey: signUpKey });
    },
  });
}
