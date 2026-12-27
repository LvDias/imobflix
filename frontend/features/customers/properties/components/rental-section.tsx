"use client";

import { ChevronDown } from "lucide-react";
import { useSearchParams } from "next/navigation";
import { useId, useRef, useState } from "react";
import { businessDate } from "@/components/shared/business-date";
import { formatDateTime } from "@/components/shared/date-time";
import { Fold } from "@/components/shared/fold";
import { LoadMore } from "@/components/shared/load-more";
import { formatMoney } from "@/components/shared/money";
import { nothingYet, useRowNote } from "@/components/shared/record-rows";
import { StatusBadge } from "@/components/shared/status-badge";
import { Value, Values } from "@/components/shared/values";
import { Button } from "@/components/ui/button";
import { formatDay } from "@/features/customers/shared/components/dates";
import { useCanSeeDocuments } from "@/features/customers/shared/components/identity-fields";
import { RecordBlock } from "@/features/customers/shared/components/record-block";
import { RecordSection } from "@/features/customers/shared/components/record-section";
import { savedPercentage } from "@/features/customers/shared/schemas/fee";
import { usePropertyOwners } from "../api/use-property";
import { useHasRentalMonths } from "../api/use-rental-months";
import {
  useRentalChanges,
  useRentals,
  useRentalSituation,
  type Rental,
  type RentalProperty,
} from "../api/use-rentals";
import { RegisterRental, useCanChangeRentals, useRegisterSheets, type RegisterSheets } from "./register-rental";
import { AddressNotice, useIsMissing } from "./address-notice";
import { EndedRental, RemoveRental, UndoAdjustment, useCanRemoveRental } from "./rental-actions";
import { RentalFiles } from "./rental-files";
import { RentalMonths, useMonthSheetControls } from "./rental-months";
import { useRentalSheetControls, useRentalSheets, type RentalSheet } from "./rental-sheets";
import { OwnerFirst } from "./rental-step";
import { changeText, feeText, guaranteeTexts, kindTexts, monthly, receiverTexts, situationText, states } from "./rental-texts";
import { PersonName, personId } from "./person-name";

type Section = { id: string; title: string; property: RentalProperty };
type Heading = React.RefObject<HTMLHeadingElement | null>;
type MonthControlsOf = ReturnType<typeof useMonthSheetControls>;

export function RentalSection({ property, ...section }: Section) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const seesAll = useCanSeeDocuments();
  const controls = useRentalSheetControls(headingRef);
  const registerSheets = useRegisterSheets(headingRef);
  const monthControlsOf = useMonthSheetControls(headingRef);
  const address = useSearchParams() as URLSearchParams | null;
  const wanted = [address?.get("locacao"), address?.get("mes")].filter(Boolean).join(" ");
  return (
    <RecordSection {...section} headingRef={headingRef} opensFor={wanted}>
      {seesAll ? (
        <Rentals
          property={property}
          headingRef={headingRef}
          controls={controls}
          monthControlsOf={monthControlsOf}
          registerSheets={registerSheets}
        />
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
      {(situation) => <SituationText>{situationText(situation, businessDate())}</SituationText>}
    </RecordBlock>
  );
}

function SituationText({ children }: { children: string }) {
  useRowNote(children.replace(/\.$/, ""));
  return <p className="text-sm tabular-nums">{children}</p>;
}

function Rentals({
  property,
  headingRef,
  controls,
  monthControlsOf,
  registerSheets,
}: {
  property: RentalProperty;
  headingRef: Heading;
  controls: ReturnType<typeof useRentalSheetControls>;
  monthControlsOf: MonthControlsOf;
  registerSheets: RegisterSheets;
}) {
  const query = useRentals(property.id);
  const owners = usePropertyOwners(property);
  const canChange = useCanChangeRentals(property);
  const { open, sheets } = useRentalSheets(property, controls);
  const listRef = useRef<HTMLUListElement>(null);
  const [choice, setChoice] = useState<boolean>();
  // From "Aluguéis do mês" and from Início. Null out of the router.
  const address = useSearchParams() as URLSearchParams | null;
  const wantedRental = address?.get("locacao");
  const isLoaded = query.data?.rows.some(({ id }) => id === wantedRental);
  const isMissing = useIsMissing(query.data && wantedRental, isLoaded);
  const now = query.data?.rows.find(({ state }) => state !== "ended");
  useRowNote(now && [states[now.state].label, monthly(now.rent_cents)].join(" · "), now?.state === "end_passed");
  useRowNote(query.data && !now && (query.data.total > 0 ? "Nenhuma em vigor" : nothingYet));

  return (
    <>
      {isMissing && (
        <AddressNotice>
          {query.hasNextPage
            ? "A locação deste link é mais antiga. Em Locações anteriores, toque em Carregar mais."
            : "A locação deste link não está mais neste imóvel."}
        </AddressNotice>
      )}
      <RecordBlock query={query} headingRef={headingRef} what="as locações">
        {({ rows, total }) => {
          const current = rows.filter(({ state }) => state !== "ended");
          const earlier = rows.filter(({ state }) => state === "ended");
          const showsEarlier = choice ?? (isMissing || earlier.some(({ id }) => id === wantedRental));
          const undoable = canChange && earlier.find(({ can_undo_ending }) => can_undo_ending);
          const draw = (rental: Rental) => (
            <RentalItem
              key={rental.id}
              rental={rental}
              property={property}
              wantedMonth={rental.id === wantedRental ? (address?.get("mes") ?? undefined) : undefined}
              canChange={canChange}
              canCorrect={Boolean(owners.data)}
              monthControlsOf={monthControlsOf}
              headingRef={headingRef}
              onOpen={(sheet, opener) => open(sheet, rental, opener)}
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
              {undoable && <EndedRental property={property} rental={undoable} headingRef={headingRef} />}
              {/* Always here: its sheet stays open while the list is read again. */}
              <RegisterRental
                property={property}
                variant="outline"
                controls={registerSheets}
                otherwise={current.length === 0 && <NoOwner property={property} />}
              />
              {earlier.length > 0 && (
                <div className="space-y-4 border-t pt-4">
                  <Button
                    variant="outline"
                    className="h-11 w-fit md:h-9"
                    aria-expanded={showsEarlier}
                    onClick={() => setChoice(!showsEarlier)}
                  >
                    Locações anteriores ({total - current.length})
                    <ChevronDown className={showsEarlier ? "rotate-180" : undefined} aria-hidden />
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
      {sheets}
    </>
  );
}

function NoOwner({ property }: { property: RentalProperty }) {
  const canChange = useCanChangeRentals(property);
  const { data, isError } = usePropertyOwners(property);
  if (!canChange) return null;
  if (isError && !data) {
    return (
      <p className="text-sm text-muted-foreground">Para registrar uma locação, é preciso carregar os proprietários.</p>
    );
  }
  // Only for rent: the header of the record already says it, with the button (RentalStep).
  if (!data || property.purpose === "rent" || data.owners.some(({ is_removed }) => !is_removed)) return null;
  return <OwnerFirst />;
}

// Empty when everybody in it had the data erased.
function Party({ label, people }: { label: string; people: Rental["tenants"] }) {
  if (people.length === 0) return null;
  return (
    <Value label={label}>
      {people.map((person) => (
        <span key={personId(person)} className="block">
          <PersonName person={person} />
          {person.share && ` · ${savedPercentage(person.share)}%`}
        </span>
      ))}
    </Value>
  );
}

// How many, and never who.
function contractSummary({ guarantee, guarantors, landlords }: Rental) {
  const count = (many: number, one: string, more: string) => many > 0 && `${many} ${many === 1 ? one : more}`;
  return [
    count(landlords.length, "locador", "locadores"),
    count(guarantors.length, "fiador", "fiadores"),
    guarantee && (guarantee === "none" ? guaranteeTexts.none : `Garantia: ${guaranteeTexts[guarantee]}`),
    "Datas, valores e taxa",
  ]
    .filter(Boolean)
    .join(" · ");
}

function RentalItem({
  rental,
  property,
  wantedMonth,
  canChange,
  canCorrect,
  monthControlsOf,
  headingRef,
  onOpen,
}: {
  rental: Rental;
  property: RentalProperty;
  // The one of the address, to be opened.
  wantedMonth: string | undefined;
  canChange: boolean;
  // The sheet needs the owners.
  canCorrect: boolean;
  monthControlsOf: MonthControlsOf;
  headingRef: Heading;
  onOpen: (sheet: RentalSheet, opener: HTMLElement) => void;
}) {
  const { ending, ends_on, guarantee, last_adjustment, management, removed_parties, starts_on, state } = rental;
  const [showsChanges, setShowsChanges] = useState(false);
  const [showsContract, setShowsContract] = useState(false);
  const propertyId = property.id;
  const hasMonths = useHasRentalMonths();
  const about = `da locação de ${formatDay(starts_on)}`;
  const [showsMore, setShowsMore] = useState(false);
  const moreId = useId();
  // Once the end passed, the alert at the top of the record asks what happened, with these buttons: not twice.
  const asksAbove = state === "end_passed";
  const canRenew = canChange && rental.can_renew && !asksAbove;
  const canAdjust = canChange && rental.can_adjust;
  const adjustsNext = canAdjust && !canRenew && !asksAbove;
  const canEnd = canChange && rental.can_end && !asksAbove;
  const canCorrectNow = canChange && rental.can_correct && canCorrect;
  const canRemove = useCanRemoveRental(rental);
  // The changes alone do not need a button before them.
  const hasMore = (canAdjust && !adjustsNext) || canEnd || canCorrectNow || canRemove;
  const adjust = (
    <Button
      variant={adjustsNext ? "default" : "outline"}
      className="h-11 md:h-9"
      onClick={(event) => onOpen("adjusting", event.currentTarget)}
    >
      Reajustar{" "}<span className="sr-only">{about}</span>
    </Button>
  );
  const today = businessDate();
  const nextRent = last_adjustment && last_adjustment.starts_on > today ? last_adjustment : undefined;
  // A day that passed asks for something, and leaves the contract for what is on sight.
  const guaranteePassed = Boolean(rental.guarantee_ends_on && rental.guarantee_ends_on < today);
  const hasAdjustment = rental.kind !== "vacation" && state !== "ended";
  const adjustmentIsDue = Boolean(hasAdjustment && rental.next_adjustment_on && rental.next_adjustment_on <= today);
  const start = <Value label="Início">{formatDay(starts_on)}</Value>;
  const guaranteeEnd = rental.guarantee_ends_on && <Value label="Garantia até">{formatDay(rental.guarantee_ends_on)}</Value>;
  const nextAdjustment = hasAdjustment && (
    <Value label="Próximo reajuste">{rental.next_adjustment_on && formatDay(rental.next_adjustment_on)}</Value>
  );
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
        <Party label="Inquilinos" people={rental.tenants} />
        {removed_parties > 0 && (
          <Value label="Dados apagados">
            {removed_parties === 1
              ? "Uma pessoa teve os dados apagados."
              : `${removed_parties} pessoas tiveram os dados apagados.`}
          </Value>
        )}
        <Value label="Aluguel">
          {monthly(rental.rent_cents)}
          {nextRent && (
            <span className="block">
              {monthly(nextRent.new_rent_cents)} a partir de {formatDay(nextRent.starts_on)}
            </span>
          )}
        </Value>
        <Value label="Dia do vencimento">{rental.due_day}</Value>
        {state === "starts_later" && start}
        <Value label="Fim">{ends_on ? formatDay(ends_on) : "Sem prazo"}</Value>
        {ending && <Value label="Encerrada em">{formatDay(ending.ended_on)}</Value>}
        {typeof ending?.penalty_cents === "number" && (
          <Value label="Multa proporcional calculada">R$ {formatMoney(ending.penalty_cents)}</Value>
        )}
        {management && <Value label="Quem recebe o aluguel">{receiverTexts[management.terms.rent_receiver]}</Value>}
        {guaranteePassed && guaranteeEnd}
        {adjustmentIsDue && nextAdjustment}
      </Values>
      <p className="text-sm text-muted-foreground">Nada daqui entra no Financeiro.</p>
      <div className="flex flex-wrap gap-2 empty:hidden">
        {canRenew && (
          <Button className="h-11 md:h-9" onClick={(event) => onOpen("renewing", event.currentTarget)}>
            Renovar{" "}<span className="sr-only">{about}</span>
          </Button>
        )}
        {adjustsNext && adjust}
        {hasMore && (
          <Button
            variant="outline"
            className="h-11 md:h-9"
            aria-expanded={showsMore}
            aria-controls={moreId}
            onClick={() => setShowsMore(!showsMore)}
          >
            Mais ações{" "}<span className="sr-only">{about}</span>
          </Button>
        )}
      </div>
      {/* Only hidden: the focus comes back to the button that opened a sheet or a question. */}
      <div id={moreId} hidden={hasMore && !showsMore} className="flex flex-wrap gap-2">
        {canAdjust && !adjustsNext && adjust}
        {canEnd && (
          <Button variant="outline" className="h-11 md:h-9" onClick={(event) => onOpen("ending", event.currentTarget)}>
            Encerrar{" "}<span className="sr-only">{about}</span>
          </Button>
        )}
        {canCorrectNow && (
          <Button
            variant="outline"
            className="h-11 md:h-9"
            onClick={(event) => onOpen("correcting", event.currentTarget)}
          >
            Corrigir{" "}<span className="sr-only">dados {about}</span>
          </Button>
        )}
        <Button
          variant="outline"
          className="h-11 md:h-9"
          aria-expanded={showsChanges}
          onClick={() => setShowsChanges(!showsChanges)}
        >
          Histórico{" "}<span className="sr-only">{about}</span>
          <ChevronDown className={showsChanges ? "rotate-180" : undefined} aria-hidden />
        </Button>
        {canRemove && <RemoveRental propertyId={propertyId} rental={rental} about={about} headingRef={headingRef} />}
      </div>
      {hasMonths && (
        <RentalMonths
          property={property}
          rental={rental}
          canChange={canChange}
          controlsOf={monthControlsOf}
          wanted={wantedMonth}
        />
      )}
      {showsChanges && (
        <Changes propertyId={propertyId} rental={rental} canChange={canChange} headingRef={headingRef} />
      )}
      <div>
        <Fold
          title="Dados do contrato"
          about={about}
          summary={contractSummary(rental)}
          isOpen={showsContract}
          onToggle={() => setShowsContract(!showsContract)}
        >
          <Values>
            <Party label="Locador" people={rental.landlords} />
            <Party label="Fiadores" people={rental.guarantors} />
            {state !== "starts_later" && start}
            {rental.term_started_on !== starts_on && (
              <Value label="Prazo atual desde">{formatDay(rental.term_started_on)}</Value>
            )}
            {amounts.map(
              ([label, cents]) =>
                typeof cents === "number" && (
                  <Value key={label} label={label}>
                    {monthly(cents)}
                  </Value>
                ),
            )}
            {guarantee && <Value label="Garantia">{guaranteeTexts[guarantee]}</Value>}
            {!guaranteePassed && guaranteeEnd}
            {rental.adjustment_index && <Value label="Índice">{rental.adjustment_index}</Value>}
            {!adjustmentIsDue && nextAdjustment}
            {management && (
              <>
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
            {ending?.reason && (
              <Value label="Motivo" wide>
                {ending.reason}
              </Value>
            )}
          </Values>
        </Fold>
        <RentalFiles propertyId={propertyId} rentalId={rental.id} about={about} hasEnded={state === "ended"} />
      </div>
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
