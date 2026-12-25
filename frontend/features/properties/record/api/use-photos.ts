import { useQuery, useQueryClient } from "@tanstack/react-query";
import { answer } from "@/lib/api/answer";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { sendWithProgress } from "@/lib/api/send";
import type { PhotoAlbum } from "./photo-album";

export type Photo = components["schemas"]["PropertyPhotoDto"];
type Loaded = components["schemas"]["PropertyPhotoListResponse"] & { signedAt: Record<string, number> };
export type PhotosWaiting = components["schemas"]["PhotosWaitingDto"];
export type PhotoKeys = { action_id: string; batch_id: string; place: number };

const preparingInterval = 3_000;
// The addresses last 10 minutes.
const addressLasts = 8 * 60_000;
const shortestWait = 30_000;

// A new signature would download again a photo that is already on the screen.
function keepAddresses(next: Omit<Loaded, "signedAt">, last: Loaded | undefined): Loaded {
  const signedAt: Loaded["signedAt"] = {};
  const data = next.data.map((photo) => {
    const known = last?.data.find(({ id }) => id === photo.id);
    const at = last?.signedAt[photo.id] ?? 0;
    const isValid = known && known.versions.length === photo.versions.length && Date.now() - at < addressLasts;
    signedAt[photo.id] = isValid ? at : Date.now();
    return isValid ? { ...photo, versions: known.versions } : photo;
  });
  return { ...next, data, signedAt };
}

// The families of routes take the same bodies and give the same answers: the types of one serve them all.
const routeOf = ({ route }: PhotoAlbum) => route as "/api/properties/{id}/photos";

export function usePhotos(album: PhotoAlbum) {
  const queryClient = useQueryClient();
  const queryKey = album.photosKey;
  return useQuery({
    queryKey,
    queryFn: async ({ signal }) => {
      const params = { path: album.path };
      const { data, error, response } = await api.GET(routeOf(album), { params, signal });
      if (!data) throw new ApiError(response, error);
      return keepAddresses(data, queryClient.getQueryData<Loaded>(queryKey));
    },
    refetchInterval: ({ state: { data } }) => {
      if (data?.data.some(({ status }) => status === "preparing")) return preparingInterval;
      // The ones that come from an agency enter by themselves.
      if (data?.meta.photos_waiting?.reason === "arriving") return shortestWait;
      const oldest = Math.min(Date.now(), ...Object.values(data?.signedAt ?? {}));
      return Math.max(oldest + addressLasts - Date.now(), shortestWait);
    },
  });
}

export function usePhotoWrites(album: PhotoAlbum) {
  const queryClient = useQueryClient();
  const reload = async () => {
    for (const shown of album.alsoShown) void queryClient.invalidateQueries(shown);
    await queryClient.invalidateQueries({ queryKey: album.photosKey });
    return queryClient.getQueryData<Loaded>(album.photosKey);
  };
  const route = routeOf(album);
  const photoRoute = `${route}/{photo_id}` as const;
  const photoPath = (photo_id: string) => ({ path: { ...album.path, photo_id } });

  async function reloading<Result>(request: Promise<Result>) {
    try {
      return await request;
    } finally {
      await reload();
    }
  }

  return {
    reload,
    readRecord: () => queryClient.invalidateQueries({ queryKey: album.recordKey, exact: true }),
    send: (file: File, query: PhotoKeys, options: { onProgress: (fraction: number) => void; signal: AbortSignal }) =>
      answer(
        api.POST(route, {
          params: { path: album.path, query },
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
          api.PUT(`${route}/order` as const, {
            params: { path: album.path },
            body: { version, photo_ids },
          }),
        ),
      ),
    saveCaption: (id: string, caption: string) =>
      reloading(
        answer(
          api.PATCH(photoRoute, {
            params: photoPath(id),
            body: { caption: caption.trim() || null },
          }),
        ),
      ),
    prepareAgain: (id: string) =>
      reloading(answer(api.POST(`${photoRoute}/preparation` as const, { params: photoPath(id) }))),
    remove: (id: string) =>
      reloading(
        api.DELETE(photoRoute, { params: photoPath(id) }).then(({ error, response }) => {
          if (!response.ok) throw new ApiError(response, error);
        }),
      ),
  };
}
