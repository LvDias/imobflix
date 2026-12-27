"use client";

import { Plus } from "lucide-react";
import { useRouter } from "next/navigation";
import { useRef, useState } from "react";
import { toast } from "sonner";
import { FormSheet } from "@/components/shared/form-sheet";
import { failureText, isStale } from "@/components/shared/failure-text";
import { dropDoubt, giveFocusBack, lastingNotice, saidDoubt } from "@/components/shared/lasting-notice";
import { photoLate } from "@/components/shared/listing-copy/copy-fields";
import type { Preview } from "@/components/shared/listing-copy/offer-review";
import { LoadMore } from "@/components/shared/load-more";
import { changeNotSaved } from "@/components/shared/messages";
import { RecordBlock } from "@/components/shared/record-block";
import { useSheet } from "@/components/shared/use-sheet";
import { Button } from "@/components/ui/button";
import { maxListings, useListings, useSiteWrites, type Listing, type MySite } from "../api/use-my-site";
import { ChooseForm } from "./choose-form";
import { Highlights, useHighlightOrder } from "./highlights";
import { ListingForm } from "./listing-form";
import { ListingRow } from "./listing-row";
import { purposesText } from "./words";

export const saidFailure = (error: unknown) => {
  if (error instanceof Error) toast.error(isStale(error) ? changeNotSaved : failureText(error));
};

// The check of the texts comes one property at a time, in the sheet that chose them.
type Task = { ids?: string[]; done: number };

export function ListingsSection({
  site,
  headingRef,
  checking,
  Preview,
}: {
  site: MySite;
  headingRef: React.RefObject<HTMLHeadingElement | null>;
  checking?: string;
  // How the others see it in the catalogue between brokers. It is of another feature: the route gives it.
  Preview?: Preview;
}) {
  const { chosen, waiting_check: waiting } = site.listings;
  const query = useListings({ is_chosen: true });
  const { highlightAgain, putBack, takeOff } = useSiteWrites();
  const order = useHighlightOrder(chosen > 0);
  const control = useSheet(headingRef);
  const [task, setTask] = useState<Task>({ done: 0 });
  const [asked, setAsked] = useState<string>();
  const listRef = useRef<HTMLUListElement>(null);
  const titleRef = useRef<HTMLHeadingElement>(null);
  // Next keeps this page when it is left, so the address may ask for another property later.
  if (checking !== asked) {
    setAsked(checking);
    if (checking) {
      setTask({ ids: [checking], done: 0 });
      control.sheet.onOpenChange(true);
    }
  }

  const router = useRouter();
  function showSheet(isOpen: boolean) {
    control.sheet.onOpenChange(isOpen);
    // The same property may be asked for again: only an address that changes opens its sheet.
    // Not when a save ends after the person left for another page.
    if (!isOpen && checking && window.location.pathname === "/meu-site") router.replace("/meu-site", { scroll: false });
  }

  function open(opener: HTMLElement, ids?: string[]) {
    setTask({ ids, done: 0 });
    control.show(opener);
  }

  async function undo(out: Listing, position: Listing["highlight_position"]) {
    const id = out.property_id;
    giveFocusBack();
    try {
      const isBack = await putBack(out);
      dropDoubt(id);
      if (!isBack) return void toast.error(changeNotSaved);
      const isPlaced = typeof position !== "number" || (await highlightAgain(id, position).catch(() => false));
      toast.success("Imóvel de volta ao site.", {
        description: isPlaced ? undefined : "Confira os destaques: ele pode ter ficado fora.",
      });
    } catch (error) {
      if (!saidDoubt(error, id, "o imóvel voltou para o site", "confira na lista antes de repetir")) saidFailure(error);
    }
  }

  async function remove(listing: Listing) {
    const id = listing.property_id;
    // Texts that nobody checked, or that changed, do not come back without being read.
    const mayUndo = !listing.holds.includes("not_checked") && !listing.has_changed_text;
    try {
      const out = await takeOff(listing);
      dropDoubt(id);
      toast.success("Imóvel fora do site.", {
        description: photoLate,
        duration: 10_000,
        classNames: lastingNotice.classNames,
        ...(mayUndo && { action: { label: "Desfazer", onClick: () => void undo(out, listing.highlight_position) } }),
      });
      return true;
    } catch (error) {
      if (!saidDoubt(error, id, "o imóvel saiu do site", "confira na lista antes de repetir")) saidFailure(error);
      return false;
    }
  }

  const id = task.ids?.[task.done];
  const next = () => {
    if (task.done + 1 === (task.ids?.length ?? 0)) return showSheet(false);
    setTask({ ...task, done: task.done + 1 });
    setTimeout(() => titleRef.current?.focus());
  };
  const isFull = chosen >= maxListings;
  const purposes = purposesText(site);
  return (
    <>
      {purposes && <p className="text-sm text-muted-foreground tabular-nums">{purposes}</p>}
      {waiting > 0 && (
        <p className="text-sm font-semibold">
          {waiting === 1
            ? "1 imóvel espera você conferir os textos e as fotos. Ele aparece primeiro."
            : `${waiting} imóveis esperam você conferir os textos e as fotos. Eles aparecem primeiro.`}
        </p>
      )}
      {isFull ? (
        <p className="text-sm">O site aceita até 200 imóveis.</p>
      ) : (
        <Button className="h-11 self-start md:h-9" onClick={(event) => open(event.currentTarget)}>
          <Plus aria-hidden />
          Escolher imóveis
        </Button>
      )}
      <Highlights order={order} headingRef={headingRef} />
      <RecordBlock query={query} headingRef={headingRef} what="os imóveis do site">
        {({ pages }) => {
          const rows = pages.flatMap(({ data }) => data);
          if (rows.length === 0) return <p className="text-sm text-muted-foreground">Nenhum imóvel no site.</p>;
          return (
            <>
              <ul ref={listRef} className="divide-y">
                {rows.map((listing) => (
                  <ListingRow
                    key={listing.property_id}
                    listing={listing}
                    siteAddress={site.state === "on" ? site.address : undefined}
                    order={order}
                    headingRef={headingRef}
                    onCheck={(opener) => open(opener, [listing.property_id])}
                    onRemove={() => remove(listing)}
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
      <FormSheet title={id ? "Conferir textos e fotos" : "Escolher imóveis"} roomy titleRef={titleRef} startsAtTitle={Boolean(id)} {...control.sheet} onOpenChange={showSheet}>
        {id && task.ids ? (
          <div key={id} className="space-y-6">
            {task.ids.length > 1 && (
              <p className="text-sm text-muted-foreground tabular-nums">
                {task.done + 1} de {task.ids.length}
              </p>
            )}
            <ListingForm id={id} titleRef={titleRef} onSaved={next} Preview={Preview} />
          </div>
        ) : (
          <ChooseForm
            room={maxListings - chosen}
            onChosen={(ids) => {
              setTask({ ids, done: 0 });
              setTimeout(() => titleRef.current?.focus());
            }}
          />
        )}
      </FormSheet>
    </>
  );
}
