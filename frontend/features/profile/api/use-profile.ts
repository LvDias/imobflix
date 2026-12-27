import { useIsMutating, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { justRead } from "@/components/shared/just-read";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { sendWithProgress } from "@/lib/api/send";

type Schemas = components["schemas"];

export type Profile = Schemas["ProfileDto"];
export type Masked = Schemas["MaskedDto"];
export type StepChange =
  | { step: "identification"; body: Schemas["IdentificationBody"] }
  | { step: "creci"; body: Schemas["CreciBody"] }
  | { step: "contact"; body: Schemas["ContactBody"] }
  | { step: "service_area"; body: Schemas["ServiceAreaBody"] }
  | { step: "presentation"; body: Schemas["PresentationBody"] }
  | { step: "bank_details"; body: Schemas["BankDetailsBody"] };
export type RevealedField =
  | "document"
  | "creci_card"
  | "bank_name"
  | "bank_branch"
  | "bank_account"
  | "bank_account_type"
  | "pix_key";
export type FileKind = "photo" | "creci-card";

type ProfileAnswer = { data?: Schemas["ProfileResponse"]; error?: Schemas["ErrorBody"]; response: Response };

const profileKey = ["profile"];

export function useProfile() {
  return useQuery({
    queryKey: profileKey,
    queryFn: async () => {
      const { data, error, response } = await api.GET("/api/profile");
      if (!data) throw new ApiError(response, error);
      return data.data;
    },
    ...justRead,
  });
}

export function useRefreshProfile() {
  const queryClient = useQueryClient();
  return () => queryClient.invalidateQueries({ queryKey: profileKey });
}

function useProfileWrite<Variables>(request: (variables: Variables) => Promise<ProfileAnswer>, mutationKey?: string[]) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationKey,
    networkMode: "always",
    gcTime: 0,
    mutationFn: async (variables: Variables) => {
      const { data, error, response } = await request(variables);
      if (!data) throw new ApiError(response, error);
      return data.data;
    },
    onSuccess: async (profile) => {
      await queryClient.cancelQueries({ queryKey: profileKey });
      queryClient.setQueryData(profileKey, profile);
    },
    onSettled: () => {
      void queryClient.invalidateQueries({ queryKey: profileKey });
    },
  });
}

function putStep({ step, body }: StepChange): Promise<ProfileAnswer> {
  switch (step) {
    case "identification":
      return api.PUT("/api/profile/identification", { body });
    case "creci":
      return api.PUT("/api/profile/creci", { body });
    case "contact":
      return api.PUT("/api/profile/contact", { body });
    case "service_area":
      return api.PUT("/api/profile/service-area", { body });
    case "presentation":
      return api.PUT("/api/profile/presentation", { body });
    case "bank_details":
      return api.PUT("/api/profile/bank-details", { body });
  }
}

export function useSaveStep() {
  return useProfileWrite(putStep);
}

const fileKey = (kind: FileKind) => ["profile-file", kind];

// Also what was sent before the person left the step and came back.
export const useIsFileBusy = (kind: FileKind) => useIsMutating({ mutationKey: fileKey(kind) }) > 0;

export function useUploadFile(kind: FileKind) {
  return useProfileWrite(
    ({ file, onProgress }: { file: File; onProgress: (fraction: number) => void }) =>
      api.PUT(`/api/profile/${kind}`, {
        body: "",
        bodySerializer: () => file,
        headers: { "Content-Type": "application/octet-stream" },
        fetch: sendWithProgress(onProgress),
      }),
    fileKey(kind),
  );
}

export function useRemoveFile(kind: FileKind) {
  return useProfileWrite<void>(() => api.DELETE(`/api/profile/${kind}`), fileKey(kind));
}

const askKey = ["creci-check-request"];

// Also when the person left the step and came back.
export const useIsAskingCreciCheck = () => useIsMutating({ mutationKey: askKey }) > 0;

export function useAskCreciCheck() {
  return useProfileWrite(
    (body: Schemas["CreciCheckRequestBody"]) => api.POST("/api/profile/creci-check-requests", { body }),
    askKey,
  );
}

export async function reveal(field: RevealedField) {
  const { data, error, response } = await api.POST("/api/profile/reveals", { body: { field } });
  if (!data) throw new ApiError(response, error);
  return data.data.value;
}

export function useReveal() {
  return useMutation({ networkMode: "always", gcTime: 0, mutationFn: reveal });
}
