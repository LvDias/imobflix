import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { isStale } from "@/components/shared/failure-text";
import { readAgain } from "@/components/shared/read-again";
import { answer } from "@/lib/api/answer";
import { api } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { sendWithProgress } from "@/lib/api/send";
import { useCurrentUser } from "@/lib/session";
import { addressLasts } from "../../shared/api/photo-addresses";

export type PhotoLogo = components["schemas"]["PhotoLogoDto"];
type Loaded = PhotoLogo & { signedAt: number };

const photoLogoKey = ["photo-logo"];
const waitingInterval = 30_000;

// A new signature would download the same logo again, every 30 seconds while the photos are made.
function keepAddress(next: PhotoLogo, last: Loaded | undefined): Loaded {
  const isValid = last?.version === next.version && Date.now() - last.signedAt < addressLasts;
  return isValid ? { ...next, logo_url: last.logo_url, signedAt: last.signedAt } : { ...next, signedAt: Date.now() };
}

export function useSeesPhotoLogo() {
  const { data: user } = useCurrentUser();
  return Boolean(user?.properties_enabled && user.workspace?.permissions.includes("property:read"));
}

export function usePhotoLogo() {
  const queryClient = useQueryClient();
  return useQuery({
    queryKey: photoLogoKey,
    queryFn: async ({ signal }) =>
      keepAddress(await answer(api.GET("/api/photo-logo", { signal })), queryClient.getQueryData<Loaded>(photoLogoKey)),
    // Stops by itself in a tab that is not visible.
    refetchInterval: ({ state: { data } }) => (data && data.photos_waiting > 0 ? waitingInterval : false),
  });
}

function useLogoWrite<Variables>(send: (variables: Variables) => Promise<PhotoLogo>) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: send,
    onSuccess: async (logo) => {
      await queryClient.cancelQueries({ queryKey: photoLogoKey });
      queryClient.setQueryData<Loaded>(photoLogoKey, (last) => keepAddress(logo, last));
    },
    // After a change made elsewhere, the person asks for the new one with "Recarregar".
    onError: (error) => {
      if (!isStale(error)) void queryClient.invalidateQueries({ queryKey: photoLogoKey });
    },
  });
}

export const useSaveLogo = () =>
  useLogoWrite(({ file, version, onProgress }: { file: File; version: number; onProgress: (fraction: number) => void }) =>
    answer(
      api.PUT("/api/photo-logo", {
        params: { query: { version } },
        body: "",
        bodySerializer: () => file,
        headers: { "Content-Type": "application/octet-stream" },
        fetch: sendWithProgress(onProgress),
      }),
    ),
  );

export const useRemoveLogo = () =>
  useLogoWrite((version: number) => answer(api.DELETE("/api/photo-logo", { params: { query: { version } } })));

export function useReadLogoAgain() {
  const queryClient = useQueryClient();
  return () => readAgain<Loaded>(queryClient, photoLogoKey);
}
