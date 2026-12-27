import { useState } from "react";
import type { CopyPhoto } from "./copy-schema";

// The addresses of the photos last 10 minutes.
export const photosLast = 8 * 60_000;

// Each reading of a draft is written in the audit, so it is read again only for the addresses of the photos.
export const renewsPhotos = {
  refetchInterval: photosLast,
  // The interval stops in a tab left behind, and the addresses do not wait for it.
  refetchOnWindowFocus: ({ state }: { state: { dataUpdatedAt: number } }) =>
    Date.now() - state.dataUpdatedAt > photosLast ? ("always" as const) : false,
};

// The photos as they were when the form opened, with the addresses of the last reading, and which ones the person could see.
export function useSeenPhotos(opened: CopyPhoto[], current: CopyPhoto[], onError: () => void) {
  // The address that did not open, of each photo: one read again is tried again. Nobody saw it, so it is not published.
  const [broken, setBroken] = useState<Record<string, string>>({});
  const newest = new Map(current.map(({ images, photo_id }) => [photo_id, images]));
  const photos = opened.map((photo) => ({
    ...photo,
    images: photo.images.length > 0 ? (newest.get(photo.photo_id) ?? photo.images) : [],
  }));
  const isSeen = ({ images, photo_id }: CopyPhoto) => images.length > 0 && broken[photo_id] !== images[0].url;
  return {
    photos,
    isSeen,
    seenIds: photos.filter(isSeen).map(({ photo_id }) => photo_id),
    onBroken: ({ images, photo_id }: CopyPhoto) => {
      setBroken((known) => ({ ...known, [photo_id]: images[0].url }));
      onError();
    },
  };
}

export type SeenPhotos = ReturnType<typeof useSeenPhotos>;
