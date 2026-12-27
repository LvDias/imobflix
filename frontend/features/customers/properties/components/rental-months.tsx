"use client";

import { useEffect, useRef, useState } from "react";
import { focusNext, useAfterRedraw } from "@/components/shared/focus-next";
import { LoadMore } from "@/components/shared/load-more";
import { RecordBlock } from "@/components/shared/record-block";
import { useRowNote } from "@/components/shared/record-rows";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { formatDay } from "@/features/customers/shared/components/dates";
import { useDocumentSheet, type DocumentSheet } from "@/features/customers/shared/components/use-lost-documents";
import { amountFields, controlFields, recordFields, toControlStart, type MonthControl } from "../api/month-answers";
import { monthsUpTo, useMonthChanges, useMonthControl, useMonthWrites, useRentalMonth, useRentalMonths } from "../api/use-rental-months";
import type { Rental, RentalProperty } from "../api/use-rentals";
import type { MonthDetail } from "../schemas/month";
import { AddressNotice, useIsMissing } from "./address-notice";
import { MonthChanges, MonthDetails, monthRow, MonthRow, type SheetAction } from "./month-details";
import { MonthAmountsForm, MonthRecordForm, recordTexts, RentalControlForm } from "./month-forms";
import { monthText } from "./month-texts";
import { PropertySheet } from "./property-form";
import { monthsHeading } from "./rental-places";

type OpenSheet = (action: SheetAction, month: MonthDetail, opener: HTMLElement) => void;
type Heading = React.RefObject<HTMLElement | null>;
const shownAtFirst = 3;

// For the component that stays without the documents: one pair for all the rentals, and only the one that opened a sheet
// has it open.
export function useMonthSheetControls(headingRef: Heading) {
  const [opened, setOpened] = useState<string>();
  const setting = useDocumentSheet(headingRef);
  const writing = useDocumentSheet(headingRef);
  return (rentalId: string) => {
    const own = (control: DocumentSheet): DocumentSheet => ({
      ...control,
      show(opener) {
        setOpened(rentalId);
        control.show(opener);
      },
      sheet: { ...control.sheet, open: control.sheet.open && opened === rentalId },
    });
    return { setting: own(setting), writing: own(writing) };
  };
}

// The months of one rental, only with the control turned on for the account. `wanted` is the month of the address.
export function RentalMonths({
  property,
  rental,
  canChange,
  controlsOf,
  wanted,
}: {
  property: RentalProperty;
  rental: Rental;
  canChange: boolean;
  controlsOf: ReturnType<typeof useMonthSheetControls>;
  wanted: string | undefined;
}) {
  const headingId = monthsHeading(rental.id).id;
  const headingRef = useRef<HTMLHeadingElement>(null);
  const query = useMonthControl(property.id, rental.id);
  const { setting, writing } = controlsOf(rental.id);
  const { openSheet, sheets } = useMonthSheets(property, rental, writing, headingRef);
  // What the sheet was opened for: the control may be turned on elsewhere behind it.
  const [isAdjusting, setIsAdjusting] = useState(false);
  const control = query.data;
  const canTurnOn = Boolean(control?.is_managed) && rental.kind !== "vacation";
  // Of one that nobody manages, there is something to say only once it has months.
  const isShown = control ? control.is_on || canTurnOn : Boolean(rental.management) || query.isLoadingError;
  const canSet = canChange && canTurnOn && control?.can_change;

  function showSetting(opener: HTMLElement, isOn: boolean) {
    setIsAdjusting(isOn);
    setting.show(opener);
    setting.landOn(() => (opener.isConnected ? opener : headingRef.current));
  }

  return (
    <>
      {isShown && (
        <section aria-labelledby={headingId} className="space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h4 id={headingId} ref={headingRef} tabIndex={-1} className="text-sm font-semibold">
              Meses{" "}<span className="sr-only">da locação de {formatDay(rental.starts_on)}</span>
            </h4>
            {canSet && control?.is_on && (
              <Button variant="ghost" className="h-11 md:h-9" onClick={(event) => showSetting(event.currentTarget, true)}>
                Ajustar controle
              </Button>
            )}
          </div>
          <RecordBlock query={query} headingRef={headingRef} what="os meses">
            {(data) =>
              data.is_on ? (
                <>
                  {canTurnOn && !data.has_removed_party && (
                    <MissingPayers control={data} onChoose={canSet ? (opener) => showSetting(opener, true) : undefined} />
                  )}
                  <Months
                    property={property}
                    rental={rental}
                    control={data}
                    canChange={canChange}
                    wanted={wanted}
                    headingRef={headingRef}
                    onOpen={openSheet}
                  />
                </>
              ) : canSet ? (
                <div className="space-y-2">
                  <p className="text-sm text-muted-foreground">
                    Acompanhe o que foi recebido, o que está atrasado e o que falta repassar.
                  </p>
                  <Button variant="outline" className="h-11 md:h-9" onClick={(event) => showSetting(event.currentTarget, false)}>
                    Controlar o mês a mês
                  </Button>
                </div>
              ) : (
                <p className="text-sm text-muted-foreground">O controle mês a mês não está ligado.</p>
              )
            }
          </RecordBlock>
        </section>
      )}
      {/* Out of the conditions: what is typed stays when a new reading takes the button away. */}
      <ControlSheet
        propertyId={property.id}
        rentalId={rental.id}
        isAdjusting={isAdjusting}
        control={setting}
        landing={() => headingRef.current}
      />
      {sheets}
    </>
  );
}

// A charge that entered the contract without this choice.
function MissingPayers({ control, onChoose }: { control: MonthControl; onChoose?: (opener: HTMLElement) => void }) {
  const names = [
    control.has_condominium_fee && !control.condominium_fee && "o condomínio",
    control.has_property_tax && !control.property_tax && "o IPTU",
  ].filter((name) => name !== false);
  if (names.length === 0) return null;
  const text = `${names.join(" e ")} ${names.length > 1 ? "estão" : "está"} fora do valor dos meses, porque falta escolher quem paga.`;
  return (
    <Alert>
      <AlertDescription className="space-y-2 text-foreground">
        <p>{text.replace(/^./, (first) => first.toUpperCase())}</p>
        {onChoose && (
          <Button variant="outline" className="h-11 md:h-9" onClick={(event) => onChoose(event.currentTarget)}>
            Escolher quem paga
          </Button>
        )}
      </AlertDescription>
    </Alert>
  );
}

export function ControlSheet({
  propertyId,
  rentalId,
  isAdjusting = false,
  description,
  control,
  landing,
}: {
  propertyId: string;
  rentalId: string;
  isAdjusting?: boolean;
  description?: string;
  control: DocumentSheet;
  // The title of the months, once they are there.
  landing: () => HTMLElement | null;
}) {
  const query = useMonthControl(propertyId, rentalId);
  const { setControl } = useMonthWrites(propertyId, rentalId);

  async function reload() {
    const { data } = await query.refetch({ throwOnError: true });
    // Turned on elsewhere: the months are already there.
    if (data?.is_on !== isAdjusting) {
      control.landOn(landing);
      control.sheet.onOpenChange(false);
      return undefined;
    }
    return data;
  }

  if (!query.data) return null;
  return (
    <PropertySheet
      title={isAdjusting ? "Ajustar controle" : "Controlar o mês a mês"}
      description={description}
      data={query.data}
      reload={reload}
      control={control}
    >
      {({ onSaved, start, ...props }) => (
        <RentalControlForm
          {...props}
          start={toControlStart(start)}
          about={start}
          propertyId={propertyId}
          recordId={rentalId}
          fieldNames={controlFields}
          save={(choices) => setControl(start, choices)}
          onSaved={() => onSaved(landing)}
        />
      )}
    </PropertySheet>
  );
}

function useMonthSheets(property: RentalProperty, rental: Rental, control: DocumentSheet, headingRef: Heading) {
  const [chosen, setChosen] = useState<{ action: SheetAction; month: MonthDetail; opener: HTMLElement }>();
  // The row has just read the month: the sheet reads it again only after a conflict.
  const month = useRentalMonth(property.id, rental.id, chosen?.month.month, false);
  const { changeAmounts, record } = useMonthWrites(property.id, rental.id);

  const openSheet: OpenSheet = (action, about, opener) => {
    setChosen({ action, month: about, opener });
    control.show(opener);
    control.landOn(() => (opener.isConnected ? opener : headingRef.current));
  };

  async function readAgain() {
    const { data } = await month.refetch({ throwOnError: true });
    if (!data) throw new Error("The month was not read.");
    return data;
  }

  if (!chosen) return { openSheet, sheets: null };
  const { action, opener } = chosen;
  const landing = () => (opener.isConnected ? opener : monthRow(chosen.month));
  const sheets = (
    <PropertySheet
      key={`${action} ${chosen.month.month}`}
      title={action === "amounts" ? "Mudar valores do mês" : recordTexts(action, chosen.month.way).title}
      data={chosen.month}
      reload={readAgain}
      control={control}
    >
      {({ onSaved, ...props }) =>
        action === "amounts" ? (
          <MonthAmountsForm
            {...props}
            readAgain={readAgain}
            recordId={`${rental.id}-${chosen.month.month}`}
            fieldNames={amountFields}
            save={(amounts, confirmsLower, actionId, about) => changeAmounts(about, amounts, confirmsLower, actionId)}
            onSaved={() => onSaved(landing)}
          />
        ) : (
          <MonthRecordForm
            {...props}
            kind={action}
            code={property.code}
            readAgain={readAgain}
            fieldNames={recordFields}
            save={(content, actionId, about) => record(about, content, actionId)}
            onSaved={() => onSaved(landing)}
          />
        )
      }
    </PropertySheet>
  );
  return { openSheet, sheets };
}

function Months({
  property,
  rental,
  control,
  canChange,
  wanted,
  headingRef,
  onOpen,
}: {
  property: RentalProperty;
  rental: Rental;
  control: MonthControl;
  canChange: boolean;
  wanted: string | undefined;
  headingRef: React.RefObject<HTMLElement | null>;
  onOpen: OpenSheet;
}) {
  const listRef = useRef<HTMLUListElement>(null);
  const [perPage, setPerPage] = useState(() => monthsUpTo(wanted));
  const query = useRentalMonths(property.id, rental.id, perPage);
  const [openMonth, setOpenMonth] = useState(wanted);
  const [showsAll, setShowsAll] = useState(false);
  const [lastWanted, setLastWanted] = useState(wanted);
  const afterRedraw = useAfterRedraw();
  if (wanted !== lastWanted) {
    setLastWanted(wanted);
    setPerPage(Math.max(perPage, monthsUpTo(wanted)));
    if (wanted) setOpenMonth(wanted);
  }

  const { data, fetchNextPage, hasNextPage, isFetching, isFetchNextPageError } = query;
  const late = data?.rows.filter(({ situation }) => situation === "late").length ?? 0;
  const toCheck = data?.rows.filter(({ isToCheck }) => isToCheck).length ?? 0;
  // Only of the months already read.
  const counted = (count: number) => (hasNextPage ? `${count} ou mais meses` : count === 1 ? "1 mês" : `${count} meses`);
  useRowNote(late > 0 && `${counted(late)} em atraso`, "first");
  useRowNote(toCheck > 0 && `${counted(toCheck)} a conferir`, true);
  const place = data && wanted ? data.rows.findIndex(({ month }) => month === wanted) : -1;
  const isFound = place >= 0;
  const isMissing = useIsMissing(data && wanted, isFound) && !hasNextPage;
  const isLooking = Boolean(wanted && data) && !isFound && hasNextPage && !isFetching && !isFetchNextPageError;
  const hasAll = showsAll || place >= shownAtFirst;

  useEffect(() => {
    if (isLooking) void fetchNextPage();
  }, [fetchNextPage, isLooking]);

  // Also when the person comes back to this page by the same link.
  useEffect(() => {
    if (isFound && wanted) monthRow({ rentalId: rental.id, month: wanted })?.focus();
  }, [isFound, rental.id, wanted]);

  return (
    <>
      {control.has_removed_party ? (
        <p className="text-sm">Os dados de uma pessoa desta locação foram apagados. Os meses ficam só para leitura.</p>
      ) : (
        !control.is_managed && (
          <p className="text-sm">Você não administra mais este aluguel. Dá para completar os meses que já têm registro.</p>
        )
      )}
      {isMissing && <AddressNotice>O mês deste link não aparece mais nesta locação.</AddressNotice>}
      <RecordBlock query={query} headingRef={headingRef} what="os meses">
        {({ rows, total }) =>
          rows.length === 0 ? (
            control.is_managed && (
              <p className="text-sm text-muted-foreground">
                O primeiro mês é {monthText(control.first_month)}. Ele aparece aqui um mês antes.
              </p>
            )
          ) : (
            <>
              <ul ref={listRef} className="divide-y">
                {(hasAll ? rows : rows.slice(0, shownAtFirst)).map((month) => (
                  <MonthRow
                    key={month.month}
                    month={month}
                    isOpen={openMonth === month.month}
                    onToggle={() => setOpenMonth(openMonth === month.month ? undefined : month.month)}
                  >
                    <OpenMonth
                      propertyId={property.id}
                      rentalId={rental.id}
                      month={month.month}
                      canChange={canChange}
                      onOpen={onOpen}
                    />
                  </MonthRow>
                ))}
              </ul>
              {!hasAll && total > shownAtFirst && (
                <Button
                  variant="outline"
                  className="h-11 md:h-9"
                  onClick={({ currentTarget }) => {
                    const first = rows[shownAtFirst];
                    setShowsAll(true);
                    if (first) afterRedraw(() => focusNext(currentTarget, monthRow(first)));
                  }}
                >
                  Ver todos os meses ({total})
                </Button>
              )}
              {hasAll && (
                <LoadMore query={query} listRef={listRef}>
                  Carregar mais
                </LoadMore>
              )}
            </>
          )
        }
      </RecordBlock>
    </>
  );
}

function OpenMonth({
  propertyId,
  rentalId,
  month,
  canChange,
  onOpen,
}: {
  propertyId: string;
  rentalId: string;
  month: string;
  canChange: boolean;
  onOpen: OpenSheet;
}) {
  const listRef = useRef<HTMLOListElement>(null);
  const query = useRentalMonth(propertyId, rentalId, month);
  const changes = useMonthChanges(propertyId, rentalId, month);
  const writes = useMonthWrites(propertyId, rentalId);
  const [rowRef] = useState<React.RefObject<HTMLElement | null>>(() => ({
    get current() {
      return monthRow({ rentalId, month });
    },
  }));
  return (
    <RecordBlock query={query} headingRef={rowRef} what="o mês">
      {(read) => {
        const about = canChange ? read : { ...read, actions: [] };
        return (
          <>
            <MonthDetails
              month={about}
              writes={writes}
              headingRef={rowRef}
              onOpen={(action, opener) => onOpen(action, read, opener)}
            />
            <RecordBlock query={changes} headingRef={rowRef} what="os registros do mês">
              {({ rows }) => (
                <>
                  <MonthChanges month={about} changes={rows} writes={writes} headingRef={rowRef} listRef={listRef} />
                  <LoadMore query={changes} listRef={listRef}>
                    Carregar mais registros
                  </LoadMore>
                </>
              )}
            </RecordBlock>
          </>
        );
      }}
    </RecordBlock>
  );
}
