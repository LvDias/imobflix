"use client";

import { ChevronDown, CircleCheck } from "lucide-react";
import { useId, useRef, useState } from "react";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { formatDay } from "@/components/shared/dates";
import { failureText } from "@/components/shared/failure-text";
import { useLandingAfterRow } from "@/components/shared/focus-next";
import { FormSheet } from "@/components/shared/form-sheet";
import { LoadMore } from "@/components/shared/load-more";
import { saidDoubt } from "@/components/shared/lasting-notice";
import { answered } from "@/components/shared/lost-write";
import { changeNotSaved } from "@/components/shared/messages";
import { formatMoney } from "@/components/shared/money";
import { RecordBlock } from "@/components/shared/record-block";
import { StatusBadge } from "@/components/shared/status-badge";
import { Button } from "@/components/ui/button";
import { ApiError } from "@/lib/api/client";
import { Authorship } from "../../record/components/authorship";
import { usePropertyPermissions } from "../../shared/api/use-properties";
import { useDevelopmentWrites, type Development, type PriceList, type PriceListChange } from "../api/use-developments";
import { usePriceList, usePriceListChanges, usePriceLists, usePriceListWrites } from "../api/use-price-lists";
import { daysText, termsText } from "../format";
import { expiredList } from "../expired-list";
import { PriceListSheet, usePriceListEditor, type PriceListEditor } from "./price-list-form";

export function AllPriceLists({
  development,
  ...sheet
}: {
  development: Development;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onCloseAutoFocus: (event: Event) => void;
}) {
  const titleRef = useRef<HTMLHeadingElement>(null);
  return (
    <FormSheet title="Todas as tabelas" {...sheet} startsAtTitle readOnly titleRef={titleRef}>
      <Lists development={development} titleRef={titleRef} />
    </FormSheet>
  );
}

function Lists({
  development,
  titleRef,
}: {
  development: Development;
  titleRef: React.RefObject<HTMLElement | null>;
}) {
  const query = usePriceLists(development.id);
  const { canWrite } = usePropertyPermissions();
  const editor = usePriceListEditor();
  const listRef = useRef<HTMLUListElement>(null);
  const canPrice = canWrite && development.floor_plans.length > 0;
  return (
    <div className="space-y-4">
      <RecordBlock query={query} headingRef={titleRef} what="as tabelas">
        {({ rows }) => (
          <>
            {rows.length === 0 && <p className="text-sm text-muted-foreground">Nenhuma tabela de preços.</p>}
            <ul ref={listRef} className="divide-y">
              {rows.map((list) => (
                <ListRow
                  key={list.id}
                  development={development}
                  list={list}
                  canRemove={canWrite}
                  editor={canPrice ? editor : undefined}
                  titleRef={titleRef}
                />
              ))}
            </ul>
            <LoadMore query={query} listRef={listRef}>
              Carregar mais
            </LoadMore>
          </>
        )}
      </RecordBlock>
      {canWrite && <PriceListSheet development={development} editor={editor} />}
    </div>
  );
}

function ListRow({
  development: { id: developmentId, catalog_version, price_list },
  list,
  canRemove,
  editor,
  titleRef,
}: {
  development: Development;
  list: PriceList;
  canRemove: boolean;
  editor: PriceListEditor | undefined;
  titleRef: React.RefObject<HTMLElement | null>;
}) {
  const { refresh } = useDevelopmentWrites();
  const { remove } = usePriceListWrites(developmentId);
  const [isOpen, setIsOpen] = useState(false);
  const [removing, setRemoving] = useState(false);
  const rowRef = useRef<HTMLLIElement>(null);
  const pricesId = useId();
  useLandingAfterRow(rowRef, titleRef);
  const { can_remove, id, saved_at, saved_by, starts_on, state } = list;
  const ofList = (
    <>
      {" "}
      <span className="sr-only">da tabela de {formatDay(starts_on)}</span>
    </>
  );

  async function confirmRemoval() {
    setRemoving(true);
    const key = `remove-${id}`;
    try {
      await answered(key, remove(id, catalog_version));
      toast.success("Tabela removida.");
    } catch (error) {
      const isInDoubt = saidDoubt(error, key, `a tabela de ${formatDay(starts_on)} foi removida`, "confira as tabelas antes de repetir");
      await refresh(developmentId);
      if (isInDoubt) return;
      const isStale = error instanceof ApiError && error.detail?.code === "conflict";
      if (error instanceof Error) toast.error(isStale ? changeNotSaved : failureText(error));
    } finally {
      setRemoving(false);
    }
  }

  return (
    <li ref={rowRef} tabIndex={-1} className="space-y-3 py-4 text-sm first:pt-0">
      <div className="space-y-1">
        <div className="flex flex-wrap items-center gap-2">
          <h3 className="font-semibold tabular-nums">{daysText(list)}</h3>
          {state === "in_force" && <StatusBadge status={{ label: "Em vigor", icon: CircleCheck, tone: "success" }} />}
          {state === "expired" && <StatusBadge status={{ ...expiredList, label: "Vencida" }} />}
          {state === "waiting" && <span className="text-muted-foreground">Ainda não começou</span>}
        </div>
        <Authorship changed_at={saved_at} changed_by={saved_by} />
      </div>
      <div className="flex flex-wrap gap-2">
        <Button
          variant="outline"
          className="h-11 md:h-9"
          aria-expanded={isOpen}
          aria-controls={pricesId}
          onClick={() => setIsOpen(!isOpen)}
        >
          Preços{ofList}
          <ChevronDown className={isOpen ? "rotate-180" : undefined} aria-hidden />
        </Button>
        {editor && (
          <Button variant="outline" className="h-11 md:h-9" onClick={(event) => editor.show(event.currentTarget, id)}>
            Corrigir{ofList}
          </Button>
        )}
        {canRemove && can_remove && (
          <ConfirmDialog
            trigger={
              <Button
                variant="outline"
                className="h-11 aria-disabled:opacity-50 md:h-9"
                aria-disabled={removing}
                onClick={(event) => {
                  if (removing) event.preventDefault();
                }}
              >
                {removing ? "Removendo…" : "Remover"}
                {ofList}
              </Button>
            }
            title={`Remover a tabela de ${formatDay(starts_on)}?`}
            description={`Ela ainda não começou.${price_list ? " A atual continua." : ""}`}
            confirmLabel="Remover"
            onConfirm={() => void confirmRemoval()}
            headingRef={titleRef}
          />
        )}
      </div>
      <div id={pricesId} hidden={!isOpen} className="space-y-4">
        {isOpen && <Prices developmentId={developmentId} listId={id} headingRef={rowRef} />}
      </div>
    </li>
  );
}

function Prices({
  developmentId,
  listId,
  headingRef,
}: {
  developmentId: string;
  listId: string;
  headingRef: React.RefObject<HTMLElement | null>;
}) {
  const list = usePriceList(developmentId, listId);
  const changes = usePriceListChanges(developmentId, listId);
  const changesRef = useRef<HTMLOListElement>(null);
  return (
    <>
      <RecordBlock query={list} headingRef={headingRef} what="os preços">
        {({ prices }) => (
          <ul className="space-y-2">
            {prices.map((price) => {
              const terms = termsText(price);
              return (
                <li key={price.floor_plan_id} className="wrap-anywhere tabular-nums">
                  {price.floor_plan_name}
                  {price.is_floor_plan_removed && " (planta removida)"}: R$ {formatMoney(price.price_cents)}
                  {terms && <span className="block text-muted-foreground">{terms}</span>}
                </li>
              );
            })}
          </ul>
        )}
      </RecordBlock>
      <RecordBlock query={changes} headingRef={headingRef} what="as alterações">
        {({ rows }) =>
          rows.length > 0 && (
            <div className="space-y-2">
              <h4 className="font-semibold">Alterações</h4>
              <ol ref={changesRef} className="divide-y">
                {rows.map((change) => (
                  <li key={change.id} tabIndex={-1} className="space-y-1 py-2 first:pt-0">
                    <ChangeText change={change} />
                    <Authorship {...change} />
                  </li>
                ))}
              </ol>
              <LoadMore query={changes} listRef={changesRef}>
                Carregar mais
              </LoadMore>
            </div>
          )
        }
      </RecordBlock>
    </>
  );
}

const valueNames = { price_cents: "", down_payment_cents: "Entrada: ", installment_cents: "Parcela: " } as const;

function ChangeText({ change: { floor_plan_name, from, from_days, to, to_days } }: { change: PriceListChange }) {
  const money = (cents: number | null | undefined) => (typeof cents === "number" ? `R$ ${formatMoney(cents)}` : "sem valor");
  const changed = (Object.keys(valueNames) as (keyof typeof valueNames)[]).filter(
    (name) => (from?.[name] ?? null) !== (to?.[name] ?? null),
  );
  return (
    <div className="space-y-1 wrap-anywhere tabular-nums">
      {from_days && to_days && (
        <p>
          Vigência: <FromTo from={daysText(from_days)} to={daysText(to_days)} />
        </p>
      )}
      {floor_plan_name &&
        changed.map((name) => (
          <p key={name}>
            {floor_plan_name}: {valueNames[name]}
            <FromTo from={money(from?.[name])} to={money(to?.[name])} />
          </p>
        ))}
    </div>
  );
}

function FromTo({ from, to }: { from: string; to: string }) {
  return (
    <>
      <span className="sr-only">de </span>
      {from} <span aria-hidden>→</span> <span className="sr-only">para </span>
      {to}
    </>
  );
}
