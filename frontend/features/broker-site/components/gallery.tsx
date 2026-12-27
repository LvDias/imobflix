"use client";

import { useContext, useRef, useState } from "react";
import { ArrowLeft, ArrowRight, Images, X } from "lucide-react";
import { Dialog } from "radix-ui";
import { cn } from "cn";
import { FrameContext } from "../preview/frame-context";
import type { Photo } from "../types";
import { buttonClass } from "./site-button";
import { SitePhoto } from "./site-photo";

const allPhotos = "fotos";
const ghost = buttonClass("outline", "border-white/50 bg-transparent text-white hover:bg-white/15 focus-visible:outline-white");

// Without JavaScript each photo is a link to all of them, one below the other.
export function Gallery({ photos, title }: { photos: Photo[]; title: string }) {
  const [shown, setShown] = useState<number>();
  const frame = useContext(FrameContext);
  const opener = useRef<HTMLElement>(null);
  const total = photos.length;
  const altOf = (index: number) => photos[index].caption || `Foto ${index + 1} de ${total} de ${title}`;

  const opening = { href: `#${allPhotos}`, "aria-haspopup": "dialog" } as const;
  const open = (event: React.MouseEvent<HTMLElement>, index: number) => {
    event.preventDefault();
    opener.current = event.currentTarget;
    setShown(index);
  };

  return (
    <div className="relative">
      <div className={cn("grid gap-1.5", total > 1 && "md:grid-cols-4 md:grid-rows-2")}>
        <a
          {...opening} onClick={(event) => open(event, 0)}
          className={cn("-mx-4 block aspect-4/3 bg-muted md:mx-0", total > 1 ? "md:col-span-2 md:row-span-2" : "md:max-h-[36rem] md:w-full")}
        >
          <SitePhoto
            images={photos[0].images}
            alt={altOf(0)}
            sizes={total > 1 ? "(min-width: 768px) 50vw, 100vw" : "100vw"}
            isFirst
            className="size-full"
          />
        </a>
        {photos.slice(1, 5).map((photo, index) => (
          <a key={photo.images[0].url} {...opening} onClick={(event) => open(event, index + 1)} className="hidden bg-muted md:block md:aspect-4/3">
            <SitePhoto images={photo.images} alt={altOf(index + 1)} upTo={960} sizes="25vw" className="size-full" />
          </a>
        ))}
      </div>
      {total > 1 && (
        <a {...opening} onClick={(event) => open(event, 0)} className={buttonClass("outline", "absolute right-0 bottom-3 md:right-3 large-text:static large-text:mt-2")}>
          <Images aria-hidden />
          Ver as {total} fotos
        </a>
      )}
      <noscript>
        <ul id={allPhotos} className="mt-6 grid gap-4">
          {photos.map((photo, index) => (
            <li key={photo.images[0].url}>
              <SitePhoto images={photo.images} alt={altOf(index)} sizes="100vw" className="w-full" />
              {photo.caption && <p>{photo.caption}</p>}
            </li>
          ))}
        </ul>
      </noscript>
      <Dialog.Root open={shown !== undefined} onOpenChange={(isOpen) => !isOpen && setShown(undefined)}>
        <Dialog.Portal container={frame ?? undefined}>
          <Dialog.Content
            aria-describedby={undefined}
            className="fixed inset-0 z-50 bg-[#111] text-white scheme-dark"
            onCloseAutoFocus={(event) => {
              event.preventDefault();
              opener.current?.focus();
            }}
          >
            <Dialog.Title className="sr-only">Fotos de {title}</Dialog.Title>
            {shown !== undefined && <Viewer photos={photos} altOf={altOf} shown={shown} onShow={setShown} />}
          </Dialog.Content>
        </Dialog.Portal>
      </Dialog.Root>
    </div>
  );
}

type ViewerProps = { photos: Photo[]; altOf: (index: number) => string; shown: number; onShow: (index: number) => void };

function Viewer({ photos, altOf, shown, onShow }: ViewerProps) {
  const touchedAt = useRef<number>(undefined);
  const total = photos.length;
  const move = (step: number) => onShow((shown + step + total) % total);
  const photo = photos[shown];
  return (
    <div
      className="flex h-full flex-col gap-2 overflow-y-auto p-4 pt-2"
      onKeyDown={(event) => {
        if (total > 1 && event.key === "ArrowLeft") move(-1);
        if (total > 1 && event.key === "ArrowRight") move(1);
      }}
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <p aria-live="polite">
          Foto {shown + 1} de {total}
        </p>
        <Dialog.Close className={ghost}>
          <X aria-hidden />
          Fechar
        </Dialog.Close>
      </div>
      <div
        className="grid min-h-40 flex-1 touch-pan-y place-items-center overflow-hidden"
        onPointerDown={(event) => {
          touchedAt.current = event.clientX;
          event.currentTarget.setPointerCapture(event.pointerId);
        }}
        onPointerUp={(event) => {
          const moved = event.clientX - (touchedAt.current ?? event.clientX);
          touchedAt.current = undefined;
          if (total > 1 && Math.abs(moved) > 40) move(moved < 0 ? 1 : -1);
        }}
      >
        <SitePhoto
          key={photo.images[0].url}
          images={photo.images}
          alt={altOf(shown)}
          sizes="100vw"
          isFirst
          className="pointer-events-none size-full min-h-0 bg-transparent object-contain"
        />
      </div>
      {photo.caption && <p className="text-center">{photo.caption}</p>}
      {total > 1 && (
        <div className="flex flex-wrap justify-center gap-2">
          <button type="button" className={ghost} onClick={() => move(-1)}>
            <ArrowLeft aria-hidden />
            Anterior
          </button>
          <button type="button" className={ghost} onClick={() => move(1)}>
            Próxima
            <ArrowRight aria-hidden />
          </button>
        </div>
      )}
    </div>
  );
}
