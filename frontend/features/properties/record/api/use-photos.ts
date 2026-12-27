import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { justRead } from "@/components/shared/just-read";
import { keptForReturn } from "@/components/shared/kept-for-return";
import { readAgain, thenReread, whileOnline } from "@/components/shared/read-again";
import { answer } from "@/lib/api/answer";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { sendWithProgress } from "@/lib/api/send";
import { addressesWait, hasExpired, keepAddresses, shortestWait, type WithAddresses } from "../../shared/api/photo-addresses";
import type { PhotoAlbum } from "./photo-album";

export type Photo = components["schemas"]["PropertyPhotoDto"];
type Loaded = WithAddresses<components["schemas"]["PropertyPhotoListResponse"]>;
export type PhotosWaiting = components["schemas"]["PhotosWaitingDto"];
export type PhotoKeys = { action_id: string; batch_id: string; place: number };

const preparingInterval = 3_000;

// The families of routes take the same bodies and give the same answers: the types of one serve them all.
const routeOf = ({ route }: PhotoAlbum) => route as "/api/properties/{id}/photos";

export function usePhotos(album: PhotoAlbum, isAllowed = true) {
  const queryClient = useQueryClient();
  const queryKey = album.photosKey;
  // The photos are kept for longer than their addresses last. An image already on the screen stays; a page that opens now
  // waits for the next reading to ask for one.
  const [expired] = useState(() => {
    const kept = queryClient.getQueryData<Loaded>(queryKey);
    return kept && hasExpired(kept.addresses) ? kept : undefined;
  });
  const query = useQuery({
    queryKey,
    ...keptForReturn,
    ...justRead,
    enabled: isAllowed,
    queryFn: async ({ signal }) => {
      const params = { path: album.path };
      const { data, error, response } = await api.GET(routeOf(album), { params, signal });
      if (!data) throw new ApiError(response, error);
      const addresses = keepAddresses(data.data, queryClient.getQueryData<Loaded>(queryKey)?.addresses);
      const photos = data.data.map((photo) => ({ ...photo, versions: addresses[photo.id].versions }));
      return { ...data, data: photos, addresses };
    },
    refetchInterval: ({ state: { data } }) => {
      if (data?.data.some(({ status }) => status === "preparing")) return preparingInterval;
      // The ones that come from an agency enter by themselves.
      if (data?.meta.photos_waiting?.reason === "arriving") return shortestWait;
      return addressesWait(data?.addresses);
    },
  });
  if (!expired || query.data !== expired) return query;
  return { ...query, data: { ...expired, data: expired.data.map((photo) => ({ ...photo, versions: [] })) } };
}

export function usePhotoWrites(album: PhotoAlbum) {
  const queryClient = useQueryClient();
  const reload = async () => {
    for (const shown of album.alsoShown) void queryClient.invalidateQueries(shown);
    await whileOnline(queryClient.invalidateQueries({ queryKey: album.photosKey }));
    return queryClient.getQueryData<Loaded>(album.photosKey);
  };
  const route = routeOf(album);
  const photoRoute = `${route}/{photo_id}` as const;
  const photoPath = (photo_id: string) => ({ path: { ...album.path, photo_id } });

  const reloading = <Result>(request: Promise<Result>) => thenReread(request, reload);

  return {
    reload,
    // For a form that starts again from what is read.
    readAgain: () => readAgain<Loaded>(queryClient, album.photosKey),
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
