"use client";

import { ChevronLeft, ChevronRight } from "lucide-react";
import { useRef, useState } from "react";
import { FormSheet } from "@/components/shared/form-sheet";
import { Button } from "@/components/ui/button";
import type { components } from "@/lib/api/schema";
import { CataloguePhoto } from "../../shared/components/catalogue-photo";

type Photo = components["schemas"]["CataloguePhotoDto"];

export function OfferPhotos({ photos }: { photos: Photo[] }) {
  // The last one stays while the sheet closes.
  const [shown, setShown] = useState(0);
  const [isOpen, setOpen] = useState(false);
  const openerRef = useRef<HTMLElement>(null);
  const total = photos.length;
  const photo = photos[shown] ?? photos[0];
  if (!photo) return null;
  const place = `Foto ${shown + 1} de ${total}`;
  const move = (step: number) => setShown((shown + step + total) % total);
  return (
    <>
      <ul aria-label="Fotos" className="grid grid-cols-2 gap-2 md:grid-cols-3 large-text:grid-cols-1">
        {photos.map((each, index) => (
          <li key={each.images[0]?.url ?? index} className={index === 0 ? "col-span-full" : undefined}>
            <button
              type="button"
              aria-haspopup="dialog"
              className="block w-full rounded-lg text-left text-sm focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring"
              onClick={(event) => {
                openerRef.current = event.currentTarget;
                setShown(index);
                setOpen(true);
              }}
            >
              <span className="sr-only">
                Ampliar foto {index + 1} de {total}
                {each.caption && ":"}
              </span>{" "}
              <CataloguePhoto
                photo={each}
                isFirst={index === 0}
                sizes={index === 0 ? "(min-width: 1024px) 40rem, 100vw" : "(min-width: 768px) 14rem, 50vw"}
                className="aspect-4/3 w-full rounded-lg"
              />
              {each.caption && <span className="block pt-1 wrap-anywhere">{each.caption}</span>}
            </button>
          </li>
        ))}
      </ul>
      <FormSheet
        title="Fotos"
        open={isOpen}
        onOpenChange={setOpen}
        startsAtTitle
        roomy
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          openerRef.current?.focus();
        }}
      >
        <figure
          className="space-y-3"
          onKeyDown={(event) => {
            if (event.key === "ArrowLeft") move(-1);
            if (event.key === "ArrowRight") move(1);
          }}
        >
          <CataloguePhoto
            key={photo.images[0]?.url}
            photo={photo}
            isFirst
            sizes="(min-width: 1024px) 46rem, 100vw"
            className="max-h-[70dvh] min-h-40 w-full rounded-lg object-contain"
          />
          <figcaption aria-live="polite" className="text-sm wrap-anywhere">
            {photo.caption ? `${place}: ${photo.caption}` : place}
          </figcaption>
          {total > 1 && (
            <div className="flex flex-wrap gap-2">
              <Button variant="outline" className="h-11" onClick={() => move(-1)}>
                <ChevronLeft aria-hidden />
                Anterior
              </Button>
              <Button variant="outline" className="h-11" onClick={() => move(1)}>
                Próxima
                <ChevronRight aria-hidden />
              </Button>
            </div>
          )}
        </figure>
      </FormSheet>
    </>
  );
}
