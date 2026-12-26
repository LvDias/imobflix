"use client";

import Link from "next/link";
import { useRef, useState } from "react";
import { toast } from "sonner";
import { formatDay } from "@/components/shared/dates";
import { failureText } from "@/components/shared/failure-text";
import { focusNext, rowAfter, useAfterRedraw } from "@/components/shared/focus-next";
import { HomeBlock, NoticeWait } from "@/components/shared/home-block";
import { dropDoubt, saidDoubt } from "@/components/shared/lasting-notice";
import { LoadMore } from "@/components/shared/load-more";
import { changeNotSaved } from "@/components/shared/messages";
import { shownTitle } from "@/components/shared/shown-element";
import { Button } from "@/components/ui/button";
import { ApiError } from "@/lib/api/client";
import { useCurrentUser } from "@/lib/session";
import { useRenewalDismissal, useRentalNotices, type RentalNotice } from "../api/use-rental-notices";

function noticeText({ date, is_past, kind, until }: RentalNotice["notice"], canChange: boolean) {
  const day = formatDay(date);
  switch (kind) {
    case "adjustment":
      return is_past ? `Reajuste era em ${day}` : `Reajuste em ${day}`;
    case "guarantee_end":
      return is_past ? `Garantia terminou em ${day}` : `Garantia termina em ${day}`;
    case "end":
      if (!is_past) return `Prazo termina em ${day}`;
      return `Prazo terminou em ${day}.${canChange ? " Diga o que aconteceu." : ""}`;
    case "renewal":
      return `O inquilino pode pedir a renovação na Justiça até ${formatDay(until ?? date)}, se o contrato cumprir as condições da lei.`;
  }
}

// Only when there is something to say, as the authorizations.
export function RentalNoticesBlock() {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const listRef = useRef<HTMLUListElement>(null);
  const { data: user } = useCurrentUser();
  // The API only tells of a rental to who sees all of its property, so the permissions say the rest.
  const canChange = ["property:write", "customer:document"].every((one) => user?.workspace?.permissions.includes(one));
  const query = useRentalNotices();
  // Here, because the row leaves, and with the last one so does the whole block.
  const afterRedraw = useAfterRedraw();
  const landAfter = (row: HTMLElement, next: HTMLElement | null) =>
    afterRedraw(() => focusNext(row, next?.isConnected ? next : (headingRef.current ?? shownTitle())));
  if (!query.data?.total) return <NoticeWait query={query} />;
  return (
    <HomeBlock title="Locações para acompanhar" count={query.data.total} empty="" query={query} headingRef={headingRef}>
      <ul ref={listRef} className="divide-y">
        {query.data.rows.map((row) => (
          <NoticeRow key={row.id} row={row} canChange={canChange} onDismissed={landAfter} />
        ))}
      </ul>
      <LoadMore query={query} listRef={listRef}>
        Carregar mais
      </LoadMore>
    </HomeBlock>
  );
}

function NoticeRow({
  row,
  canChange,
  onDismissed,
}: {
  row: RentalNotice;
  canChange: boolean;
  onDismissed: (row: HTMLElement, next: HTMLElement | null) => void;
}) {
  const { code, notice, property_id, rental_id: id, title } = row;
  const rowRef = useRef<HTMLLIElement>(null);
  const dismiss = useRenewalDismissal();
  const [isPending, setIsPending] = useState(false);

  async function understood() {
    const element = rowRef.current;
    const next = element && rowAfter(element);
    setIsPending(true);
    try {
      await dismiss(row);
      dropDoubt(id);
      if (element) onDismissed(element, next);
    } catch (error) {
      if (saidDoubt(error, id, "o aviso foi dispensado", "confira no Início antes de repetir")) return;
      if (!(error instanceof Error)) return;
      toast.error(error instanceof ApiError && error.status === 409 ? changeNotSaved : failureText(error));
    } finally {
      setIsPending(false);
    }
  }

  return (
    <li ref={rowRef} tabIndex={-1} className="space-y-1 py-3 text-sm wrap-anywhere">
      <Link
        href={`/imoveis/${property_id}`}
        className="inline-flex min-h-11 items-center font-semibold text-primary underline md:min-h-0"
      >
        {title}
      </Link>
      <p>
        <span className="text-muted-foreground">{code}</span> · {noticeText(notice, canChange)}
      </p>
      {notice.kind === "renewal" && canChange && (
        <Button
          variant="outline"
          className="h-11 aria-disabled:opacity-50 md:h-9"
          aria-disabled={isPending}
          onClick={() => {
            if (!isPending) void understood();
          }}
        >
          Entendi<span className="sr-only">: renovação do imóvel {code}</span>
        </Button>
      )}
    </li>
  );
}
