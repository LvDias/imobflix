"use client";

import Link from "next/link";
import { useRef, useState } from "react";
import { toast } from "sonner";
import { businessDate } from "@/components/shared/business-date";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { formatDateTime } from "@/components/shared/date-time";
import { failureText } from "@/components/shared/failure-text";
import { changeNotSaved } from "@/components/shared/messages";
import { LoadMore } from "@/components/shared/load-more";
import { formatMoney } from "@/components/shared/money";
import { shownElement } from "@/components/shared/shown-element";
import { StatusBadge } from "@/components/shared/status-badge";
import { Value, Values } from "@/components/shared/values";
import { Button } from "@/components/ui/button";
import { formatDay } from "@/features/customers/shared/components/dates";
import { useCanSeeDocuments } from "@/features/customers/shared/components/identity-fields";
import { RecordBlock } from "@/features/customers/shared/components/record-block";
import { RecordSection } from "@/features/customers/shared/components/record-section";
import { useSheet } from "@/features/customers/shared/components/use-sheet";
import { ApiError } from "@/lib/api/client";
import { usePropertyOwners } from "../api/use-property";
import {
  useRentalChanges,
  useRentals,
  useRentalSituation,
  useRentalWrites,
  type Rental,
  type RentalProperty,
} from "../api/use-rentals";
import { Gone, PropertySheet } from "./property-form";
import { RegisterRental, useCanChangeRentals } from "./register-rental";
import { RentAdjustmentForm } from "./rent-adjustment-form";
import { RentalForm } from "./rental-form";
import { changeText, feeText, guaranteeTexts, kindTexts, monthly, receiverTexts, situationText, states } from "./rental-texts";

type Section = { id: string; title: string; property: RentalProperty };
type Heading = React.RefObject<HTMLHeadingElement | null>;
type Sheet = "adjusting" | "correcting";

export function RentalSection({ property, ...section }: Section) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const seesAll = useCanSeeDocuments();
  return (
    <RecordSection {...section} headingRef={headingRef}>
      {seesAll ? (
        <Rentals property={property} headingRef={headingRef} />
      ) : (
        <Situation property={property} headingRef={headingRef} />
      )}
    </RecordSection>
  );
}

function Situation({ property, headingRef }: { property: RentalProperty; headingRef: Heading }) {
  const query = useRentalSituation(property);
  return (
    <RecordBlock query={query} headingRef={headingRef} what="a situação da locação">
      {(situation) => <p className="text-sm tabular-nums">{situationText(situation, businessDate())}</p>}
    </RecordBlock>
  );
}

function Rentals({ property, headingRef }: { property: RentalProperty; headingRef: Heading }) {
  const query = useRentals(property.id);
  const owners = usePropertyOwners(property);
  const canChange = useCanChangeRentals();
  const adjusting = useSheet(headingRef);
  const correcting = useSheet(headingRef);
  const listRef = useRef<HTMLUListElement>(null);
  // The sheets are out of the list: what is typed stays when a new reading takes the button away.
  const [chosen, setChosen] = useState<Rental>();
  const [showsEarlier, setShowsEarlier] = useState(false);

  async function reload() {
    const { data } = await query.refetch({ throwOnError: true });
    const rental = data?.rows.find(({ id }) => id === chosen?.id);
    if (data && !rental) throw new Gone("Esta locação não existe mais. O que você digitou não foi salvo.");
    return rental;
  }

  return (
    <>
      <RecordBlock query={query} headingRef={headingRef} what="as locações">
        {({ rows, total }) => {
          const current = rows.filter(({ state }) => state !== "ended");
          const earlier = rows.filter(({ state }) => state === "ended");
          const draw = (rental: Rental) => (
            <RentalItem
              key={rental.id}
              rental={rental}
              propertyId={property.id}
              canChange={canChange}
              canCorrect={Boolean(owners.data)}
              headingRef={headingRef}
              onOpen={(sheet, opener) => {
                setChosen(rental);
                ({ adjusting, correcting })[sheet].show(opener);
              }}
            />
          );
          return (
            <>
              {current.length > 0 ? (
                <ul className="divide-y">{current.map(draw)}</ul>
              ) : (
                <p className="text-sm text-muted-foreground">
                  {total === 0 ? "Nenhuma locação registrada." : "Nenhuma locação em vigor."}
                </p>
              )}
              {/* Always here: its sheet stays open while the list is read again. */}
              <RegisterRental
                property={property}
                variant="outline"
                otherwise={current.length === 0 && <NoOwner property={property} />}
              />
              {earlier.length > 0 && (
                <div className="space-y-4 border-t pt-4">
                  <Button
                    variant="outline"
                    className="h-11 w-fit md:h-9"
                    aria-expanded={showsEarlier}
                    onClick={() => setShowsEarlier(!showsEarlier)}
                  >
                    Locações anteriores ({total - current.length})
                  </Button>
                  {showsEarlier && (
                    <>
                      <ul ref={listRef} className="divide-y">
                        {earlier.map(draw)}
                      </ul>
                      <LoadMore query={query} listRef={listRef}>
                        Carregar mais
                      </LoadMore>
                    </>
                  )}
                </div>
              )}
            </>
          );
        }}
      </RecordBlock>
      {chosen && (
        <PropertySheet key={`adjusting ${chosen.id}`} title="Reajustar aluguel" data={chosen} reload={reload} control={adjusting}>
          {(props) => <RentAdjustmentForm {...props} propertyId={property.id} />}
        </PropertySheet>
      )}
      {chosen && owners.data && (
        <PropertySheet
          key={`correcting ${chosen.id}`}
          title="Corrigir locação"
          data={{ ...owners.data, rental: chosen }}
          reload={async () => {
            const [rental, people] = await Promise.all([reload(), owners.refetch({ throwOnError: true })]);
            return rental && people.data && { ...people.data, rental };
          }}
          control={correcting}
        >
          {(props) => <RentalForm {...props} property={property} />}
        </PropertySheet>
      )}
    </>
  );
}

function NoOwner({ property }: { property: RentalProperty }) {
  const canChange = useCanChangeRentals();
  const { data, isError } = usePropertyOwners(property);
  if (!canChange) return null;
  if (isError && !data) {
    return (
      <p className="text-sm text-muted-foreground">Para registrar uma locação, é preciso carregar os proprietários.</p>
    );
  }
  if (!data || data.owners.some(({ is_removed }) => !is_removed)) return null;
  return (
    <div className="space-y-2">
      <p className="text-sm text-muted-foreground">
        Para registrar uma locação, adicione antes um proprietário ao imóvel.
      </p>
      <Button variant="outline" className="h-11 md:h-9" onClick={() => shownElement("#proprietarios")?.focus()}>
        Ir para Proprietários
      </Button>
    </div>
  );
}

function People({ people }: { people: Rental["tenants"] }) {
  return people.map(({ contact_id, is_removed, name }) => (
    <span key={contact_id} className="block">
      {is_removed ? (
        `${name} (cliente removido)`
      ) : (
        <Link href={`/clientes/${contact_id}`} className="text-primary underline">
          {name}
        </Link>
      )}
    </span>
  ));
}

function RentalItem({
  rental,
  propertyId,
  canChange,
  canCorrect,
  headingRef,
  onOpen,
}: {
  rental: Rental;
  propertyId: string;
  canChange: boolean;
  // The sheet needs the owners.
  canCorrect: boolean;
  headingRef: Heading;
  onOpen: (sheet: Sheet, opener: HTMLElement) => void;
}) {
  const { ending, ends_on, guarantee, last_adjustment, management, removed_parties, starts_on, state } = rental;
  const [showsChanges, setShowsChanges] = useState(false);
  const about = `da locação de ${formatDay(starts_on)}`;
  const nextRent = last_adjustment && last_adjustment.starts_on > businessDate() ? last_adjustment : undefined;
  // Empty when everybody in it had the data erased.
  const parties: [string, Rental["tenants"]][] = [
    ["Locador", rental.landlords],
    ["Inquilinos", rental.tenants],
    ["Fiadores", rental.guarantors],
  ];
  const amounts: [string, number | null | undefined][] = [
    ["Condomínio", rental.condominium_fee_cents],
    ["IPTU", rental.property_tax_cents],
  ];
  return (
    <li tabIndex={-1} className="space-y-4 py-4 first:pt-0 last:pb-0">
      <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
        <h3 className="text-sm font-semibold">{kindTexts[rental.kind]}</h3>
        <StatusBadge status={states[state]} />
      </div>
      <Values>
        {parties.map(
          ([label, people]) =>
            people.length > 0 && (
              <Value key={label} label={label}>
                <People people={people} />
              </Value>
            ),
        )}
        {removed_parties > 0 && (
          <Value label="Dados apagados">
            {removed_parties === 1
              ? "Uma pessoa teve os dados apagados."
              : `${removed_parties} pessoas tiveram os dados apagados.`}
          </Value>
        )}
        <Value label="Início">{formatDay(starts_on)}</Value>
        <Value label="Fim">{ends_on ? formatDay(ends_on) : "Sem prazo"}</Value>
        {rental.term_started_on !== starts_on && (
          <Value label="Prazo atual desde">{formatDay(rental.term_started_on)}</Value>
        )}
        {ending && <Value label="Encerrada em">{formatDay(ending.ended_on)}</Value>}
        <Value label="Aluguel">
          {monthly(rental.rent_cents)}
          {nextRent && (
            <span className="block">
              {monthly(nextRent.new_rent_cents)} a partir de {formatDay(nextRent.starts_on)}
            </span>
          )}
        </Value>
        {amounts.map(
          ([label, cents]) =>
            typeof cents === "number" && (
              <Value key={label} label={label}>
                {monthly(cents)}
              </Value>
            ),
        )}
        <Value label="Dia do vencimento">{rental.due_day}</Value>
        {guarantee && <Value label="Garantia">{guaranteeTexts[guarantee]}</Value>}
        {rental.guarantee_ends_on && <Value label="Garantia até">{formatDay(rental.guarantee_ends_on)}</Value>}
        {rental.adjustment_index && <Value label="Índice">{rental.adjustment_index}</Value>}
        {rental.kind !== "vacation" && state !== "ended" && (
          <Value label="Próximo reajuste">{rental.next_adjustment_on && formatDay(rental.next_adjustment_on)}</Value>
        )}
        {management && (
          <>
            <Value label="Quem recebe o aluguel">{receiverTexts[management.terms.rent_receiver]}</Value>
            {feeText(management) && <Value label="Taxa de administração">{feeText(management)}</Value>}
            {typeof management.rent_minus_fee_cents === "number" && (
              <Value label="Aluguel menos a taxa">
                {monthly(management.rent_minus_fee_cents)}
                <span className="block text-muted-foreground">
                  É só uma conta. O valor do proprietário também depende de quem paga condomínio e IPTU.
                </span>
              </Value>
            )}
            {management.terms.transfer_day && <Value label="Dia do repasse">{management.terms.transfer_day}</Value>}
          </>
        )}
        {typeof rental.brokerage_cents === "number" && (
          <Value label="Comissão da locação">R$ {formatMoney(rental.brokerage_cents)}</Value>
        )}
        {typeof ending?.penalty_cents === "number" && (
          <Value label="Multa proporcional calculada">R$ {formatMoney(ending.penalty_cents)}</Value>
        )}
        {ending?.reason && (
          <Value label="Motivo" wide>
            {ending.reason}
          </Value>
        )}
      </Values>
      <p className="text-sm text-muted-foreground">Nada daqui entra no Financeiro.</p>
      <div className="flex flex-wrap gap-2">
        {canChange && rental.can_adjust && (
          <Button className="h-11 md:h-9" onClick={(event) => onOpen("adjusting", event.currentTarget)}>
            Reajustar<span className="sr-only"> {about}</span>
          </Button>
        )}
        {canChange && rental.can_correct && canCorrect && (
          <Button
            variant="outline"
            className="h-11 md:h-9"
            onClick={(event) => onOpen("correcting", event.currentTarget)}
          >
            Corrigir<span className="sr-only"> dados {about}</span>
          </Button>
        )}
        <Button
          variant="outline"
          className="h-11 md:h-9"
          aria-expanded={showsChanges}
          onClick={() => setShowsChanges(!showsChanges)}
        >
          Alterações<span className="sr-only"> {about}</span>
        </Button>
      </div>
      {showsChanges && (
        <Changes propertyId={propertyId} rental={rental} canChange={canChange} headingRef={headingRef} />
      )}
    </li>
  );
}

function Changes({
  propertyId,
  rental,
  canChange,
  headingRef,
}: {
  propertyId: string;
  rental: Rental;
  canChange: boolean;
  headingRef: Heading;
}) {
  const listRef = useRef<HTMLOListElement>(null);
  const query = useRentalChanges(propertyId, rental.id);
  const undoable = canChange && rental.can_undo_adjustment ? rental.last_adjustment : null;
  return (
    <RecordBlock query={query} headingRef={headingRef} what="as alterações">
      {({ rows }) => (
        <>
          <ol ref={listRef} className="divide-y">
            {rows.map((change) => (
              <li key={change.id} tabIndex={-1} className="space-y-1 py-3 text-sm first:pt-0 last:pb-0">
                <p>{changeText(change)}</p>
                <p className="text-muted-foreground wrap-anywhere">
                  {change.changed_by?.name ?? "Autor não disponível"},{" "}
                  <time dateTime={change.changed_at}>{formatDateTime(change.changed_at)}</time>
                </p>
                {undoable && change.kind === "adjusted" && change.adjustment?.id === undoable.id && (
                  <UndoAdjustment propertyId={propertyId} rental={rental} adjustment={undoable} headingRef={headingRef} />
                )}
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

function UndoAdjustment({
  propertyId,
  rental,
  adjustment,
  headingRef,
}: {
  propertyId: string;
  rental: Rental;
  adjustment: NonNullable<Rental["last_adjustment"]>;
  headingRef: Heading;
}) {
  const { undoAdjustment } = useRentalWrites(propertyId);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const [isUndoing, setIsUndoing] = useState(false);
  const previous = `R$ ${formatMoney(adjustment.old_rent_cents)}`;

  async function undo() {
    const button = triggerRef.current;
    const row = button?.closest("li");
    setIsUndoing(true);
    try {
      await undoAdjustment(rental, adjustment.id);
      // The button leaves with the adjustment, and the row stays.
      if (document.activeElement === document.body || document.activeElement === button) row?.focus();
      toast.success(`Reajuste desfeito. O aluguel voltou para ${previous}.`);
    } catch (error) {
      if (!(error instanceof Error)) return;
      const isStale = error instanceof ApiError && error.status === 409 && error.detail?.code !== "refused";
      toast.error(isStale ? changeNotSaved : failureText(error));
    } finally {
      setIsUndoing(false);
    }
  }

  return (
    <ConfirmDialog
      trigger={
        <Button
          ref={triggerRef}
          variant="outline"
          className="h-11 aria-disabled:opacity-50 md:h-9"
          aria-disabled={isUndoing}
          onClick={(event) => {
            if (isUndoing) event.preventDefault();
          }}
        >
          {isUndoing ? "Desfazendo…" : "Desfazer reajuste"}
        </Button>
      }
      title="Desfazer este reajuste?"
      description={`O aluguel volta para ${previous}. O histórico guarda os dois.`}
      confirmLabel="Desfazer"
      onConfirm={() => void undo()}
      headingRef={headingRef}
    />
  );
}
