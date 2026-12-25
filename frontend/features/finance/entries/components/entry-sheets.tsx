"use client";

import { cn } from "cn";
import { Fragment, useRef, useState } from "react";
import Link from "next/link";
import { ArrowLeftRight, FileUp, Wallet, type LucideIcon } from "lucide-react";
import { parseAsString, useQueryState } from "nuqs";
import { businessDate } from "@/components/shared/business-date";
import { FormSheet } from "@/components/shared/form-sheet";
import { useOwnAddress } from "@/components/shared/use-own-address";
import { Skeleton } from "@/components/ui/skeleton";
import type { Entry } from "../../shared/api/entry-invoice";
import type { Book } from "../../shared/api/use-books";
import { useCatalog, type Catalog } from "../../shared/api/use-catalog";
import { bookLabel } from "../../shared/components/book-picker";
import { FinanceBlock } from "../../shared/components/finance-block";
import { focusHeadingIfLost, useClosedWhenGone, type HeadingRef } from "../../shared/components/record-sheet";
import { useFinanceAddress } from "../../shared/components/use-finance-address";
import type { Period } from "../../shared/periods";
import { EntryForm, type EntryDraft } from "./entry-form";
import { LinkedEntry } from "./linked-entry";
import { PersonalMoneyForm } from "./personal-money-form";
import { SettleForm } from "./settle-form";
import { TransferEdit } from "./transfer-edit";
import { TransferForm, type TransferDraft } from "./transfer-form";
import { cardIn } from "../options";
import { useEntryFilters } from "./use-entry-filters";

type Shown =
  | { kind: "new"; draft?: EntryDraft }
  | { kind: "entry" | "settle"; entry: Entry }
  | { kind: "more" | "personal" }
  | { kind: "transfer"; draft?: TransferDraft }
  | { kind: "transfer-edit"; id: string };

export type ShowFrom = (trigger: HTMLElement, next: Shown) => void;

export function useEntrySheets() {
  const [asksNew, setNovo] = useQueryState("novo", parseAsString);
  const novo = useOwnAddress(asksNew);
  const isNew = novo === "1";
  const isMore = novo === "acoes";
  const origem = useOwnAddress(useQueryState("origem", parseAsString)[0]);
  const address = `${novo} ${origem}`;
  const [lastAddress, setLastAddress] = useState(address);
  // This hook asked for the address that is about to arrive, and already chose what it shows.
  const [asked, setAsked] = useState(false);
  const [opened, setOpened] = useState(false);
  const [{ shown, opening }, setView] = useState<{ shown: Shown; opening: number }>({
    shown: { kind: isMore ? "more" : "new" },
    opening: 0,
  });
  const triggerRef = useRef<HTMLElement>(null);

  const change = (next: Shown) => setView((last) => ({ shown: next, opening: last.opening + 1 }));
  // A link that comes back to the page with another request starts over, without the old draft.
  if (address !== lastAddress) {
    setLastAddress(address);
    setAsked(false);
    if ((isNew || isMore) && !asked) change({ kind: isMore ? "more" : "new" });
  }

  const show = (next: Shown) => {
    change(next);
    setOpened(next.kind !== "new");
    setAsked(next.kind === "new" && !isNew);
    void setNovo(next.kind === "new" ? "1" : null);
  };
  const showFrom: ShowFrom = (trigger, next) => {
    triggerRef.current = trigger;
    show(next);
  };
  const close = () => {
    setOpened(false);
    void setNovo(null);
  };
  return { shown, opening, open: isNew || isMore || opened, show, showFrom, close, setOpened, triggerRef };
}

// "Lançar no cartão" and the list of one card start the entry on that card.
function onCard(source: string, { cards }: Catalog): EntryDraft | undefined {
  const known = cards.some(({ id }) => id === cardIn(source));
  return known ? { type: "expense", date: businessDate(), source } : undefined;
}

const transferText = "Registra a saída em um livro e a entrada no outro. O dinheiro não é movimentado.";

function titleOf(shown: Shown) {
  switch (shown.kind) {
    case "new":
      return "Novo lançamento";
    case "entry":
      return shown.entry.has_hidden_side ? shown.entry.description : "Editar lançamento";
    case "settle":
      return "Marcar como efetivado";
    case "more":
      return "Mais ações";
    case "personal":
      return "Gasto pago com dinheiro pessoal";
    case "transfer":
      return "Transferência entre livros";
    case "transfer-edit":
      return "Editar transferência";
  }
}

const descriptionOf = ({ kind }: Shown, book: Book) => {
  if (kind === "more") return undefined;
  return kind === "transfer" || kind === "transfer-edit" ? transferText : `Livro: ${bookLabel(book)}`;
};

export function EntrySheets({
  sheets: { shown, opening, open, show, close, setOpened, triggerRef },
  book,
  period,
  headingRef,
}: {
  sheets: ReturnType<typeof useEntrySheets>;
  book: Book;
  period: Period;
  headingRef: HeadingRef;
}) {
  useClosedWhenGone(setOpened);

  const catalog = useCatalog(book.id);
  const { origem } = useEntryFilters().filters;
  const form = { book, headingRef, onClose: close };
  return (
    <FormSheet
      title={titleOf(shown)}
      noticeName={shown.kind === "entry" && shown.entry.has_hidden_side ? "Lançamento" : undefined}
      description={descriptionOf(shown, book)}
      open={open}
      onOpenChange={(next) => !next && close()}
      startsAtTitle={shown.kind !== "new" && shown.kind !== "more"}
      onCloseAutoFocus={() => {
        if (triggerRef.current?.isConnected) triggerRef.current.focus();
        focusHeadingIfLost(headingRef);
      }}
    >
      <Fragment key={opening}>
        {shown.kind === "more" && <MoreActions book={book} onChoose={(kind) => show({ kind })} />}
        {shown.kind === "settle" && <SettleForm {...form} entry={shown.entry} />}
        {shown.kind === "personal" && <PersonalMoneyForm {...form} />}
        {shown.kind === "transfer" && <TransferForm {...form} draft={shown.draft} />}
        {shown.kind === "transfer-edit" && <TransferEdit {...form} id={shown.id} />}
        {(shown.kind === "new" || shown.kind === "entry") && (
          <FinanceBlock
            query={catalog}
            errorText="Não foi possível carregar o formulário."
            skeleton={<FormSkeleton />}
          >
            {(choices) =>
              shown.kind === "entry" && (shown.entry.is_linked || shown.entry.has_hidden_side) ? (
                <LinkedEntry
                  {...form}
                  entry={shown.entry}
                  catalog={choices}
                  onOpenTransfer={(id) => show({ kind: "transfer-edit", id })}
                />
              ) : (
                <EntryForm
                  {...form}
                  period={period}
                  catalog={choices}
                  entry={shown.kind === "entry" ? shown.entry : undefined}
                  draft={shown.kind === "new" ? (shown.draft ?? onCard(origem, choices)) : undefined}
                  onAnother={(draft) => show({ kind: "new", draft })}
                  onTransfer={(draft) => show({ kind: "transfer", draft })}
                />
              )
            }
          </FinanceBlock>
        )}
      </Fragment>
    </FormSheet>
  );
}

const rowClass = "flex h-12 w-full items-center gap-3 rounded-md px-3 text-left text-base hover:bg-accent hover:text-accent-foreground";

function MoreActions({ book, onChoose }: { book: Book; onChoose: (kind: "transfer" | "personal") => void }) {
  const { href } = useFinanceAddress();
  const action = (kind: "transfer" | "personal", Icon: LucideIcon, label: string) => (
    <li>
      <button type="button" className={rowClass} onClick={() => onChoose(kind)}>
        <Icon className="size-5" aria-hidden />
        {label}
      </button>
    </li>
  );
  return (
    <ul>
      {action("transfer", ArrowLeftRight, "Transferência entre livros")}
      {book.kind === "business" && action("personal", Wallet, "Gasto pago com dinheiro pessoal")}
      <li>
        <Link href={href("/financeiro/importar")} className={cn(rowClass, "h-auto min-h-12 py-1")}>
          <FileUp className="size-5" aria-hidden />
          <span>
            Importar extrato
            <span className="block text-sm text-muted-foreground">Arquivo OFX ou CSV do banco</span>
          </span>
        </Link>
      </li>
    </ul>
  );
}

function FormSkeleton() {
  return (
    <div className="space-y-6">
      {Array.from({ length: 4 }, (_, index) => (
        <Skeleton key={index} className="h-16 w-full" />
      ))}
    </div>
  );
}
