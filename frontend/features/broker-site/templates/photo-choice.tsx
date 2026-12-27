"use client";

import { useQuery } from "@tanstack/react-query";
import { ImageOff } from "lucide-react";
import { useRef, useState } from "react";
import { Delayed } from "@/components/shared/delayed";
import { ErrorState } from "@/components/shared/error-state";
import { retryAdvice } from "@/components/shared/failure-text";
import { FormField } from "@/components/shared/form-field";
import { Pagination } from "@/components/shared/pagination";
import { Button } from "@/components/ui/button";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { SitePhoto } from "../components/site-photo";
import { previewListingQuery, previewListingsQuery } from "../preview/api";
import type { ListingCard, Purpose } from "../types";

const purposeNames: Record<Purpose, string> = { sale: "À venda", rent: "Para alugar" };
const grid = "grid grid-cols-2 gap-2 large-text:grid-cols-1 sm:grid-cols-3";
const option =
  "block w-full rounded-md border p-1.5 text-left text-sm outline-offset-2 hover:border-input aria-pressed:border-foreground aria-pressed:ring-1 aria-pressed:ring-foreground";
const photoAddress = "/api/site/preview/photos/";

// The only name of a photo outside of the property is in its address.
const keyOfPhoto = (url: string) => url.split("/").at(-2) ?? "";

function ChosenPhoto({ photoKey }: { photoKey: string }) {
  const [failed, setFailed] = useState<string>();
  if (failed === photoKey) {
    return (
      <p className="flex items-center gap-2 text-sm">
        <ImageOff className="size-5 shrink-0" aria-hidden />
        Esta foto saiu do site. Escolha outra.
      </p>
    );
  }
  return (
    // eslint-disable-next-line @next/next/no-img-element
    <img
      src={`${photoAddress}${photoKey}/320`}
      alt="Foto escolhida"
      className="aspect-4/3 w-40 max-w-full rounded-md bg-muted object-cover"
      onError={() => setFailed(photoKey)}
    />
  );
}

function Failed({ readings }: { readings: { error: Error | null; isFetching: boolean; refetch: () => unknown }[] }) {
  return (
    <ErrorState
      description={retryAdvice(readings[0].error)}
      retrying={readings.some(({ isFetching }) => isFetching)}
      onRetry={() => readings.forEach(({ refetch }) => void refetch())}
    />
  );
}

const Loading = () => (
  <Delayed>
    <p className="text-sm">Carregando…</p>
  </Delayed>
);

function PhotosOf({ listing, chosen, onChoose, onBack }: { listing: ListingCard; chosen: string; onChoose: (key: string) => void; onBack: () => void }) {
  const reading = useQuery(previewListingQuery(listing.code));
  const photos = reading.data?.photos;
  return (
    <div className="space-y-3">
      <Button variant="outline" className="h-11 md:h-9" onClick={onBack}>
        Escolher outro imóvel
      </Button>
      <p className="text-sm font-semibold wrap-anywhere">
        {listing.title} · {listing.code}
      </p>
      {reading.isError && reading.data === undefined && <Failed readings={[reading]} />}
      {reading.isPending && <Loading />}
      {reading.data === null && <p className="text-sm">Este imóvel saiu do site. Escolha outro.</p>}
      {photos && (
        <ul className={grid}>
          {photos.map(({ images, caption }, index) => {
            const key = keyOfPhoto(images[0].url);
            return (
              <li key={key}>
                <button type="button" aria-pressed={key === chosen} className={option} onClick={() => onChoose(key)}>
                  <SitePhoto images={images} alt={caption || `Foto ${index + 1} de ${photos.length}`} upTo={640} sizes="12rem" className="aspect-4/3 w-full" />
                </button>
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}

// Only the properties that are on the site now, as in its own list.
export function PhotoChoice({ label, chosen, onChoose }: { label: string; chosen: string; onChoose: (key: string) => void }) {
  const [asked, setAsked] = useState<{ purpose?: Purpose; page: number }>({ page: 1 });
  const [listing, setListing] = useState<ListingCard>();
  const group = useRef<HTMLDivElement>(null);
  const reading = useQuery(previewListingsQuery(asked));
  const page = reading.data;
  // What was pressed leaves the screen.
  const show = (next?: ListingCard) => {
    setListing(next);
    group.current?.focus();
  };
  return (
    <div ref={group} tabIndex={-1} role="group" aria-label={`Foto de um imóvel: ${label}`} className="space-y-3 outline-none">
      {chosen && <ChosenPhoto photoKey={chosen} />}
      {listing ? (
        <PhotosOf listing={listing} chosen={chosen} onChoose={onChoose} onBack={() => show()} />
      ) : (
        <>
          {!page && (reading.isError ? <Failed readings={[reading]} /> : <Loading />)}
          {page && page.purposes.length > 1 && (
            <FormField label="Imóveis">
              {(field) => (
                <NativeSelect
                  {...field}
                  value={page.purpose}
                  onChange={(event) => setAsked({ purpose: event.target.value as Purpose, page: 1 })}
                >
                  {page.purposes.map(({ purpose }) => (
                    <NativeSelectOption key={purpose} value={purpose}>
                      {purposeNames[purpose]}
                    </NativeSelectOption>
                  ))}
                </NativeSelect>
              )}
            </FormField>
          )}
          {page && page.meta.total === 0 && <p className="text-sm">Ainda não há nenhum imóvel no site.</p>}
          {page && page.meta.total > 0 && (
            <ul className={grid}>
              {page.data.map((one) => (
                <li key={one.code}>
                  <button type="button" className={option} onClick={() => show(one)}>
                    <SitePhoto images={one.cover.images} alt="" upTo={640} sizes="12rem" className="aspect-4/3 w-full" />
                    <span className="mt-1 block wrap-anywhere">{one.title}</span>
                    <span className="block text-muted-foreground">{one.code}</span>
                  </button>
                </li>
              ))}
            </ul>
          )}
          {page && page.meta.total > page.meta.per_page && (
            <Pagination
              page={page.meta.page}
              total={page.meta.total}
              totalPages={Math.ceil(page.meta.total / page.meta.per_page)}
              onPageChange={(next) => setAsked({ purpose: page.purpose, page: next })}
            />
          )}
        </>
      )}
    </div>
  );
}
