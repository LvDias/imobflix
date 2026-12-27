"use client";

import { Building2, Plus } from "lucide-react";
import { useRef, useState } from "react";
import { EmptyState } from "@/components/shared/empty-state";
import { FormSheet, SheetPage } from "@/components/shared/form-sheet";
import type { DeskRow } from "@/components/shared/listing-copy/holds";
import { OfferForm } from "@/components/shared/listing-copy/offer-form";
import { LoadMore } from "@/components/shared/load-more";
import { RecordBlock } from "@/components/shared/record-block";
import { useSheet } from "@/components/shared/use-sheet";
import { Button } from "@/components/ui/button";
import { OfferView } from "../../property/components/offer-view";
import { useCatalogueAccess } from "../../shared/api/use-catalogue";
import { maxOffers, useDesk } from "../api/use-offers";
import { ChooseOffer } from "./choose-offer";
import { ConfirmReaders } from "./confirm-readers";
import { OfferRow, type Task } from "./offer-row";
import { RestoredBlock } from "./restored-block";

type Opened = { task: Task | "offer"; id: string; code?: string };

const titles = {
  offer: "Conferir textos e fotos",
  check: "Conferir textos e fotos",
  readers: "Quem vê no catálogo",
  partners: "Autorização do proprietário",
};

export function OffersPage() {
  const { canWrite } = useCatalogueAccess();
  const headingRef = useRef<HTMLHeadingElement>(null);
  const titleRef = useRef<HTMLHeadingElement>(null);
  const listRef = useRef<HTMLUListElement>(null);
  const query = useDesk({ is_offered: true });
  const control = useSheet(headingRef);
  // Without one, the sheet is the list of what may be offered.
  const [opened, setOpened] = useState<Opened>();
  const total = query.data?.pages.at(-1)?.meta.total ?? 0;

  const open = (task: Task, { code, property_id: id }: DeskRow, opener: HTMLElement) => {
    setOpened({ task, id, code });
    control.show(opener);
  };
  const close = () => control.sheet.onOpenChange(false);
  const add = (
    <Button
      className="h-11 self-start md:h-9"
      onClick={(event) => {
        setOpened(undefined);
        control.show(event.currentTarget);
      }}
    >
      <Plus aria-hidden />
      Pôr um imóvel
    </Button>
  );
  const title = !opened ? "Pôr um imóvel" : opened.task === "restore" ? `Quem vê o ${opened.code}?` : titles[opened.task];
  const isRoomy = !opened || opened.task === "check" || opened.task === "offer";
  return (
    <SheetPage value="catalogue-offers">
      <div className="flex max-w-3xl flex-col gap-6">
        <div className="space-y-2">
          <h3 ref={headingRef} tabIndex={-1} className="scroll-mt-24 text-base font-semibold">
            Meus no catálogo
          </h3>
          <p className="text-sm text-muted-foreground">
            Outros corretores veem só o bairro. O endereço aparece para quem você liberar. O proprietário nunca aparece.
          </p>
        </div>
        <RestoredBlock canWrite={canWrite} headingRef={headingRef} onOpen={open} />
        {total > 0 && canWrite && (total >= maxOffers ? <p className="text-sm">O catálogo aceita até 200 imóveis seus.</p> : add)}
        <RecordBlock query={query} headingRef={headingRef} what="os seus imóveis do catálogo">
          {({ pages }) => {
            const rows = pages.flatMap(({ data }) => data);
            if (rows.length === 0) {
              return (
                <EmptyState
                  icon={Building2}
                  title="Nenhum imóvel seu no catálogo"
                  description="Escolha os que outros corretores podem oferecer."
                  action={canWrite && add}
                />
              );
            }
            return (
              <>
                <ul ref={listRef} aria-label="Meus no catálogo" className="divide-y">
                  {rows.map((row) => (
                    <OfferRow
                      key={row.property_id}
                      row={row}
                      canWrite={canWrite}
                      headingRef={headingRef}
                      onOpen={(task, opener) => open(task, row, opener)}
                    />
                  ))}
                </ul>
                <LoadMore query={query} listRef={listRef}>
                  Carregar mais
                </LoadMore>
              </>
            );
          }}
        </RecordBlock>
      </div>
      <FormSheet title={title} roomy={isRoomy} titleRef={titleRef} startsAtTitle={Boolean(opened)} {...control.sheet}>
        {!opened && (
          <ChooseOffer
            onChosen={(id) => {
              setOpened({ task: "offer", id });
              setTimeout(() => titleRef.current?.focus());
            }}
          />
        )}
        {opened?.task === "restore" && <ConfirmReaders key={opened.id} id={opened.id} titleRef={titleRef} onSaved={close} />}
        {opened && opened.task !== "restore" && (
          <OfferForm
            key={`${opened.id} ${opened.task}`}
            id={opened.id}
            titleRef={titleRef}
            onSaved={close}
            Preview={OfferView}
            isOffering={opened.task === "offer"}
            only={opened.task === "readers" || opened.task === "partners" ? opened.task : undefined}
          />
        )}
      </FormSheet>
    </SheetPage>
  );
}
