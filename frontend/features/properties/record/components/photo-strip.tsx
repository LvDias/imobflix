"use client";

import { Images } from "lucide-react";
import { flushSync } from "react-dom";
import { isAwaited } from "@/components/shared/just-read";
import { shownElement } from "@/components/shared/shown-element";
import { Button } from "@/components/ui/button";
import { cn } from "cn";
import { counted } from "../../shared/format";
import { propertyAlbum } from "../api/photo-album";
import { usePhotos } from "../api/use-photos";

// The closed row has to be open before a button of it can take the focus.
export function goToAddPhotos() {
  flushSync(() => shownElement("#fotos")?.focus());
  shownElement("[data-add-photos]")?.focus();
}

const place = "h-44 w-full overflow-hidden rounded-xl bg-muted sm:h-64";

// The first photos, at the top of the record. What is done with them stays in "Fotos".
export function PhotoStrip({ propertyId, canEdit }: { propertyId: string; canEdit: boolean }) {
  const query = usePhotos(propertyAlbum(propertyId));
  const photos = query.data;
  // The page waits for the list only for a while. Without any photo, the place goes away when the answer comes.
  if (!photos) return isAwaited(query) ? <div aria-hidden className={place} /> : null;
  if (photos.data.length === 0) {
    if (!canEdit || photos.meta.photos_waiting) return null;
    return (
      <Button variant="outline" className="h-24 w-full border-dashed" onClick={goToAddPhotos}>
        <Images aria-hidden />
        Pôr fotos
      </Button>
    );
  }
  const ready = photos.data.filter(({ status, versions }) => status === "ready" && versions.length > 0).slice(0, 3);
  // The addresses of the ones read before are asked for again.
  const isOnItsWay = photos.data.some(({ status, versions }) => status === "ready" && versions.length === 0);
  if (ready.length === 0) return isOnItsWay ? <div aria-hidden className={place} /> : null;
  const more = photos.data.length - ready.length;
  return (
    <button
      type="button"
      className={cn(place, "relative flex gap-1 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring")}
      onClick={() => shownElement("#fotos")?.focus()}
    >
      <span className="sr-only">Ver {counted(photos.data.length, "foto", "fotos")}</span>
      {ready.map(({ id, versions }, index) => (
        // The browser asks the storage directly: the image cache of Next would keep a copy.
        // eslint-disable-next-line @next/next/no-img-element
        <img
          key={id}
          src={versions[0].url}
          srcSet={versions.map(({ url, width }) => `${url} ${width}w`).join(", ")}
          sizes={index === 0 ? "(min-width: 768px) 32rem, 66vw" : "(min-width: 768px) 16rem, 33vw"}
          alt=""
          className={index === 0 ? "h-full min-w-0 flex-2 object-cover" : "h-full min-w-0 flex-1 object-cover"}
        />
      ))}
      {more > 0 && (
        <span aria-hidden className="absolute right-2 bottom-2 rounded-md bg-background px-2 py-1 text-sm font-medium">
          +{more}
        </span>
      )}
    </button>
  );
}
