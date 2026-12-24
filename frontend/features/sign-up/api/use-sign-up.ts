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

async function readSignUpAccess(signal: AbortSignal) {
  const { data } = await api.GET("/api/sign-ups", { signal });
  if (!data) return "unknown";
  if (data.data.open) return "open";
  const invitation = await api.GET("/api/opened-invitation", { signal });
  if (invitation.data) return "invited";
  return invitation.response.status === 404 ? "closed" : "unknown";
}

// closed: only whoever opened an invitation in this browser may sign up.
// unknown is an answer, not an error: the page shows the form, because the server refuses by itself. An error would be
// asked again when the person comes back to the tab, and the form would leave the screen with what was typed.
export function useSignUpAccess() {
  return useQuery({
    queryKey: ["sign-up", "access"],
    networkMode: "always",
    staleTime: Infinity,
    queryFn: () => readSignUpAccess(AbortSignal.timeout(5_000)).catch(() => "unknown" as const),
  });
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
