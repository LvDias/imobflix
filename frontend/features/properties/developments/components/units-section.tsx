"use client";

import { Plus } from "lucide-react";
import Link from "next/link";
import { useId, useRef, useState } from "react";
import { isFocusAround, useAfterRedraw, useLandingAfterRow } from "@/components/shared/focus-next";
import { FormSheet } from "@/components/shared/form-sheet";
import { LoadMore } from "@/components/shared/load-more";
import { formatMoney } from "@/components/shared/money";
import { Pagination } from "@/components/shared/pagination";
import { unitName } from "@/components/shared/property-text";
import { RecordBlock } from "@/components/shared/record-block";
import { RecordSection } from "@/components/shared/record-section";
import { useSheet } from "@/components/shared/use-sheet";
import { Button } from "@/components/ui/button";
import { Authorship } from "../../record/components/authorship";
import { RecordSheet } from "../../record/components/record-form";
import type { Development, FloorPlan } from "../api/use-developments";
import { unitsPerPage, useUnitHistory, useUnitPermissions, useUnits, useUnitWrites, type Unit } from "../api/use-units";
import { historyText } from "../unit-texts";
import { RenewForm } from "./reservation-form";
import { AskButton, RunButton, Situation, UnitButton, useUnitActions } from "./unit-actions";
import { UnitForm, type UnitRecord } from "./unit-form";

type Kind = "form" | "renew" | "history";
type Show = (opener: HTMLElement, kind: Kind, unit?: Unit) => void;

export function UnitsSection({ development, ...section }: { id: string; title: string; development: Development }) {
  const { floor_plans: plans, id } = development;
  const { canWrite } = useUnitPermissions();
  const headingRef = useRef<HTMLHeadingElement>(null);
  const { query, ...pages } = useUnitPages(id);
  const { reload } = useUnitWrites(id);
  // One sheet for all the rows: a unit that somebody else removed must not take the open one away.
  const control = useSheet(headingRef);
  const [{ kind, unit }, setAsked] = useState<{ kind: Kind; unit?: Unit }>({ kind: "form" });
  const editorOf = (own: Kind) => ({
    field: undefined,
    show: control.show,
    sheet: { ...control.sheet, open: control.sheet.open && kind === own },
  });
  const show: Show = (opener, kind, unit) => {
    setAsked({ kind, unit });
    control.show(opener);
  };
  const record: UnitRecord = { id, unit, plans };
  const canAdd = canWrite && plans.length > 0;

  return (
    <RecordSection
      {...section}
      headingRef={headingRef}
      action={
        canAdd && (
          <Button variant="outline" className="h-11 md:h-9" onClick={(event) => show(event.currentTarget, "form")}>
            <Plus aria-hidden />
            Adicionar unidade
          </Button>
        )
      }
    >
      <p className="text-sm text-muted-foreground">A situação oficial é a da construtora.</p>
      {canWrite && plans.length === 0 && <p className="text-sm">Cadastre uma planta para adicionar unidades.</p>}
      <RecordBlock query={query} headingRef={headingRef} what="as unidades">
        {({ data: units, meta }) => (
          <>
            {meta.total === 0 && (
              <div className="space-y-1 text-sm">
                <p className="font-semibold">Nenhuma unidade ainda</p>
                <p className="text-muted-foreground">Cadastre só as unidades que você está negociando.</p>
              </div>
            )}
            {units.length > 0 && (
              <ul className="divide-y">
                {units.map((unit) => (
                  <UnitRow
                    key={unit.id}
                    unit={unit}
                    plan={plans.find((plan) => plan.id === unit.floor_plan_id)}
                    canRemove={canWrite && development.can_manage}
                    show={show}
                    sectionRef={headingRef}
                  />
                ))}
              </ul>
            )}
            <UnitPages {...pages} total={meta.total} focusRef={headingRef} />
          </>
        )}
      </RecordBlock>
      {canWrite && development.can_manage && <RemovedUnits developmentId={id} />}
      {canWrite && (
        <RecordSheet
          title={unit ? "Editar unidade" : "Adicionar unidade"}
          record={record}
          reload={async () => {
            const now = unit && (await reload(unit.id));
            return now && { ...record, unit: now };
          }}
          editor={editorOf("form")}
        >
          {(props) => <UnitForm {...props} />}
        </RecordSheet>
      )}
      {canWrite && unit && (
        <RecordSheet
          title="Renovar reserva"
          record={{ id: unit.id, unit }}
          reload={async (unitId) => {
            const now = await reload(unitId);
            return now && { id: now.id, unit: now };
          }}
          editor={editorOf("renew")}
        >
          {(props) => <RenewForm {...props} />}
        </RecordSheet>
      )}
      {unit && <UnitHistory unit={unit} sheet={editorOf("history").sheet} />}
    </RecordSection>
  );
}

function useUnitPages(developmentId: string, removed = false) {
  const [page, setPage] = useState(1);
  const query = useUnits(developmentId, page, removed);
  const totalPages = Math.max(1, Math.ceil((query.data?.meta.total ?? 0) / unitsPerPage));
  // The last page got empty.
  if (query.data && !query.isPlaceholderData && page > totalPages) setPage(totalPages);
  return { query, page, totalPages, setPage };
}

function UnitPages({
  page,
  setPage,
  total,
  totalPages,
  focusRef,
}: Omit<ReturnType<typeof useUnitPages>, "query"> & { total: number; focusRef: React.RefObject<HTMLElement | null> }) {
  if (totalPages <= 1) return null;
  return (
    <Pagination
      page={page}
      totalPages={totalPages}
      total={total}
      onPageChange={(next) => {
        setPage(next);
        focusRef.current?.focus();
      }}
    />
  );
}

function UnitRow({
  unit,
  plan,
  canRemove,
  show,
  sectionRef,
}: {
  unit: Unit;
  plan: FloorPlan | undefined;
  canRemove: boolean;
  show: Show;
  sectionRef: React.RefObject<HTMLElement | null>;
}) {
  const { canReserve, canWrite } = useUnitPermissions();
  const [showsMore, setShowsMore] = useState(false);
  const moreId = useId();
  const rowRef = useRef<HTMLLIElement>(null);
  const nameRef = useRef<HTMLHeadingElement>(null);
  const afterRedraw = useAfterRedraw();
  useLandingAfterRow(rowRef, sectionRef);
  // The button of what was done may be gone with the situation it was for.
  const actions = useUnitActions(unit, () =>
    afterRedraw(() => {
      if (isFocusAround(nameRef.current)) nameRef.current?.focus();
    }),
  );
  const { floor, price_cents, reservation, situation } = unit;
  const price = price_cents ?? plan?.price?.price_cents;
  const asksForAnswer = situation === "expired" || situation === "deal_ended";
  // An open deal without its id is one that the person does not see, and the API refuses the answer.
  const isUnseen = reservation?.is_deal_open && !reservation.deal_id;
  const answers = canReserve && reservation && !isUnseen && situation !== "sold" && (
    <>
      {reservation.is_deal_open && (
        <UnitButton unit={unit} onClick={(event) => show(event.currentTarget, "renew", unit)}>
          Renovar
        </UnitButton>
      )}
      <AskButton unit={unit} action="release" actions={actions} headingRef={nameRef} />
    </>
  );
  const sell = <AskButton unit={unit} action="sell" actions={actions} headingRef={nameRef} />;
  const history = (
    <UnitButton unit={unit} onClick={(event) => show(event.currentTarget, "history", unit)}>
      Histórico
    </UnitButton>
  );

  return (
    <li ref={rowRef} tabIndex={-1} className="space-y-2 py-4 text-sm first:pt-0 last:pb-0">
      <h3 ref={nameRef} tabIndex={-1} className="scroll-mt-20 text-base font-semibold wrap-anywhere">
        {unitName(unit)}
      </h3>
      <p className="wrap-anywhere">{[floor && `Andar: ${floor}`, plan?.name].filter(Boolean).join(" · ")}</p>
      <p className="tabular-nums">
        {typeof price_cents !== "number" && "Preço da planta"}
        {typeof price === "number" && `${typeof price_cents === "number" ? "" : ": "}R$ ${formatMoney(price)}`}
      </p>
      <Situation unit={unit} />
      {canReserve && (situation === "available" || asksForAnswer) && (
        <p className="text-muted-foreground">Para reservar, abra o negócio e escolha esta unidade.</p>
      )}
      <div className="flex flex-wrap gap-2 empty:hidden">
        {reservation?.deal_id && (
          <Button asChild variant="outline" className="h-11 md:h-9">
            <Link href={`/negocios/${reservation.deal_id}`}>
              Ver negócio <span className="sr-only">{unitName(unit)}</span>
            </Link>
          </Button>
        )}
        {canWrite && situation === "available" && (
          <RunButton unit={unit} action="check" actions={actions}>
            Marcar como conferida hoje
          </RunButton>
        )}
        {asksForAnswer && answers}
        {canWrite && asksForAnswer && sell}
        {canWrite && situation === "sold" && (
          <RunButton unit={unit} action="undoSale" actions={actions}>
            Desfazer venda
          </RunButton>
        )}
        {canWrite ? (
          <UnitButton unit={unit} aria-expanded={showsMore} aria-controls={moreId} onClick={() => setShowsMore(!showsMore)}>
            Mais ações
          </UnitButton>
        ) : (
          history
        )}
      </div>
      {/* Only hidden: the focus comes back to the button that opened a sheet or a question. */}
      {canWrite && (
        <div id={moreId} hidden={!showsMore} className="flex flex-wrap gap-2">
          {situation === "reserved" && answers}
          {situation === "available" && sell}
          <UnitButton unit={unit} onClick={(event) => show(event.currentTarget, "form", unit)}>
            Editar
          </UnitButton>
          {history}
          {canRemove && <AskButton unit={unit} action="remove" actions={actions} headingRef={sectionRef} />}
        </div>
      )}
    </li>
  );
}

function UnitHistory({ unit, sheet }: { unit: Unit; sheet: ReturnType<typeof useSheet>["sheet"] }) {
  const titleRef = useRef<HTMLHeadingElement>(null);
  return (
    <FormSheet title={`Histórico: ${unitName(unit)}`} {...sheet} startsAtTitle readOnly titleRef={titleRef}>
      <Events unit={unit} titleRef={titleRef} />
    </FormSheet>
  );
}

function Events({ unit, titleRef }: { unit: Unit; titleRef: React.RefObject<HTMLElement | null> }) {
  const query = useUnitHistory(unit.development_id, unit.id);
  const listRef = useRef<HTMLOListElement>(null);
  return (
    <RecordBlock query={query} headingRef={titleRef} what="o histórico">
      {({ rows }) => (
        <>
          <ol ref={listRef} className="divide-y">
            {rows.map((entry) => (
              <li key={entry.id} tabIndex={-1} className="space-y-1 py-3 text-sm first:pt-0 last:pb-0">
                <p className="wrap-anywhere tabular-nums">{historyText(entry)}</p>
                <Authorship {...entry} />
              </li>
            ))}
          </ol>
          <LoadMore query={query} listRef={listRef}>
            Carregar mais
          </LoadMore>
        </>
      )}
    </RecordBlock>
  );
}

function RemovedUnits({ developmentId }: { developmentId: string }) {
  const [isOpen, setIsOpen] = useState(false);
  const id = useId();
  return (
    <div className="space-y-4 border-t pt-4">
      <Button
        variant="outline"
        className="h-11 md:h-9"
        aria-expanded={isOpen}
        aria-controls={id}
        onClick={() => setIsOpen(!isOpen)}
      >
        Unidades removidas
      </Button>
      <div id={id} hidden={!isOpen}>
        {isOpen && <RemovedList developmentId={developmentId} />}
      </div>
    </div>
  );
}

function RemovedList({ developmentId }: { developmentId: string }) {
  const areaRef = useRef<HTMLDivElement>(null);
  const { query, ...pages } = useUnitPages(developmentId, true);
  return (
    <div ref={areaRef} tabIndex={-1} role="group" aria-label="Unidades removidas" className="space-y-4">
      <RecordBlock query={query} headingRef={areaRef} what="as unidades removidas">
        {({ data: units, meta }) => (
          <>
            {meta.total === 0 && <p className="text-sm text-muted-foreground">Nenhuma unidade removida.</p>}
            {units.length > 0 && (
              <ul className="divide-y">
                {units.map((unit) => (
                  <RemovedRow key={unit.id} unit={unit} areaRef={areaRef} />
                ))}
              </ul>
            )}
            <UnitPages {...pages} total={meta.total} focusRef={areaRef} />
          </>
        )}
      </RecordBlock>
    </div>
  );
}

function RemovedRow({ unit, areaRef }: { unit: Unit; areaRef: React.RefObject<HTMLElement | null> }) {
  const rowRef = useRef<HTMLLIElement>(null);
  useLandingAfterRow(rowRef, areaRef);
  const actions = useUnitActions(unit, () => {});
  return (
    <li ref={rowRef} tabIndex={-1} className="flex flex-wrap items-center justify-between gap-2 py-3 text-sm first:pt-0 last:pb-0">
      <span className="min-w-0 wrap-anywhere">{unitName(unit)}</span>
      <RunButton unit={unit} action="restore" actions={actions}>
        Restaurar
      </RunButton>
    </li>
  );
}
