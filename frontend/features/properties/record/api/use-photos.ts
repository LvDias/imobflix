import { useQuery, useQueryClient } from "@tanstack/react-query";
import { answer } from "@/lib/api/answer";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { sendWithProgress } from "@/lib/api/send";
import { propertiesKey, propertyKey } from "../../shared/api/use-properties";

export type Photo = components["schemas"]["PropertyPhotoDto"];
type Album = components["schemas"]["PropertyPhotoListResponse"] & { signedAt: Record<string, number> };
export type PhotoKeys = { action_id: string; batch_id: string; place: number };

const preparingInterval = 3_000;
// The addresses last 10 minutes.
const addressLasts = 8 * 60_000;
const shortestWait = 30_000;

// A new signature would download again a photo that is already on the screen.
function keepAddresses(next: Omit<Album, "signedAt">, last: Album | undefined): Album {
  const signedAt: Album["signedAt"] = {};
  const data = next.data.map((photo) => {
    const known = last?.data.find(({ id }) => id === photo.id);
    const at = last?.signedAt[photo.id] ?? 0;
    const isValid = known && known.versions.length === photo.versions.length && Date.now() - at < addressLasts;
    signedAt[photo.id] = isValid ? at : Date.now();
    return isValid ? { ...photo, versions: known.versions } : photo;
  });
  return { ...next, data, signedAt };
}

const photosKey = (propertyId: string) => [...propertyKey(propertyId), "photos"];

export function usePhotos(propertyId: string) {
  const queryClient = useQueryClient();
  const queryKey = photosKey(propertyId);
  return useQuery({
    queryKey,
    queryFn: async ({ signal }) => {
      const params = { path: { id: propertyId } };
      const { data, error, response } = await api.GET("/api/properties/{id}/photos", { params, signal });
      if (!data) throw new ApiError(response, error);
      return keepAddresses(data, queryClient.getQueryData<Album>(queryKey));
    },
    refetchInterval: ({ state: { data } }) => {
      if (data?.data.some(({ status }) => status === "preparing")) return preparingInterval;
      const oldest = Math.min(Date.now(), ...Object.values(data?.signedAt ?? {}));
      return Math.max(oldest + addressLasts - Date.now(), shortestWait);
    },
  });
}

export function usePhotoWrites(propertyId: string) {
  const queryClient = useQueryClient();
  const reload = async () => {
    void queryClient.invalidateQueries({ queryKey: [...propertiesKey, "list"] });
    await queryClient.invalidateQueries({ queryKey: photosKey(propertyId) });
  };
  const photoPath = (photo_id: string) => ({ path: { id: propertyId, photo_id } });

  async function reloading<Result>(request: Promise<Result>) {
    try {
      return await request;
    } finally {
      await reload();
    }
  }

  return {
    reload,
    send: (file: File, query: PhotoKeys, options: { onProgress: (fraction: number) => void; signal: AbortSignal }) =>
      answer(
        api.POST("/api/properties/{id}/photos", {
          params: { path: { id: propertyId }, query },
          body: "",
          bodySerializer: () => file,
          headers: { "Content-Type": "application/octet-stream" },
          fetch: sendWithProgress(options.onProgress),
          signal: options.signal,
        }),
      ),
    reorder: (version: number, photo_ids: string[]) =>
      reloading(
        answer(
          api.PUT("/api/properties/{id}/photos/order", {
            params: { path: { id: propertyId } },
            body: { version, photo_ids },
          }),
        ),
      ),
    saveCaption: (id: string, caption: string) =>
      reloading(
        answer(
          api.PATCH("/api/properties/{id}/photos/{photo_id}", {
            params: photoPath(id),
            body: { caption: caption.trim() || null },
          }),
        ),
      ),
    prepareAgain: (id: string) =>
      reloading(answer(api.POST("/api/properties/{id}/photos/{photo_id}/preparation", { params: photoPath(id) }))),
    remove: (id: string) =>
      reloading(
        api.DELETE("/api/properties/{id}/photos/{photo_id}", { params: photoPath(id) }).then(({ error, response }) => {
          if (!response.ok) throw new ApiError(response, error);
        }),
      ),
  };
}
