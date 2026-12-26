"use client";

import { focusNext } from "@/components/shared/focus-next";
import { formatMoney } from "@/components/shared/money";
import { formatDay } from "@/features/customers/shared/components/dates";
import { useCurrentUser } from "@/lib/session";
import { useHasRentalMonths, useMonthControl } from "../api/use-rental-months";
import { useRentalWrites, type Rental, type RentalProperty } from "../api/use-rentals";
import { ConfirmedRemoval, ConfirmedWrite, useReportedWrite, WriteButton } from "./confirmed-write";
import { FilesThatLeave } from "./rental-files";
import { endedRentalId, rentalSection } from "./rental-places";

type Heading = React.RefObject<HTMLElement | null>;
type Props = { propertyId: string; rental: Rental; about?: string; headingRef: Heading };

export function GoOnWithoutEnd({ propertyId, rental, about, headingRef }: Props) {
  const { changeEnd } = useRentalWrites(propertyId);
  return (
    <ConfirmedWrite
      recordId={rental.id}
      label="Segue sem prazo"
      about={about}
      pendingLabel="Salvando…"
      title="A locação segue sem prazo?"
      description="Ela fica em vigor até você encerrar."
      confirmLabel="Segue sem prazo"
      destructive={false}
      write={() => changeEnd(rental, null)}
      notice="A locação segue sem prazo."
      landing={rentalSection}
      headingRef={headingRef}
    />
  );
}

export function useCanRemoveRental(rental: Rental) {
  const permissions = useCurrentUser().data?.workspace?.permissions ?? [];
  return rental.can_remove && ["property:manage", "customer:document"].every((one) => permissions.includes(one));
}

export function RemoveRental({ propertyId, rental, about, headingRef }: Props) {
  const { remove } = useRentalWrites(propertyId);
  return (
    <ConfirmedRemoval
      recordId={rental.id}
      label="Excluir registro"
      about={about}
      pendingLabel="Excluindo…"
      title="Excluir o registro desta locação?"
      description={`Use só se ela foi registrada por engano. Se a locação acabou, use Encerrar. O contrato, o histórico e os arquivos dela são apagados de vez.${rental.state === "ended" ? "" : " O imóvel vai para Fora do mercado, a não ser que já esteja Vendido."} Não dá para desfazer.`}
      write={() => remove(rental)}
      notice="Registro da locação excluído."
      landing={rentalSection}
      headingRef={headingRef}
    >
      <FilesThatLeave propertyId={propertyId} rentalId={rental.id} />
    </ConfirmedRemoval>
  );
}

export function UndoAdjustment({
  adjustment,
  propertyId,
  rental,
  headingRef,
}: Props & { adjustment: NonNullable<Rental["last_adjustment"]> }) {
  const { undoAdjustment } = useRentalWrites(propertyId);
  const previous = `R$ ${formatMoney(adjustment.old_rent_cents)}`;
  return (
    <ConfirmedWrite
      recordId={rental.id}
      label="Desfazer reajuste"
      pendingLabel="Desfazendo…"
      title="Desfazer este reajuste?"
      description={`O aluguel volta para ${previous}. O histórico guarda os dois.`}
      confirmLabel="Desfazer"
      write={() => undoAdjustment(rental, adjustment.id)}
      notice={`Reajuste desfeito. O aluguel voltou para ${previous}.`}
      // The row of the history stays.
      landing={(button) => button.closest("li")}
      headingRef={headingRef}
    />
  );
}

// The last one, while the ending can be undone. Said from what the API answers, so it is the same wherever it was ended.
export function EndedRental({ property, rental, headingRef }: { property: RentalProperty; rental: Rental; headingRef: Heading }) {
  const { putOnMarket, undoEnding } = useRentalWrites(property.id);
  const { isPending, run } = useReportedWrite(`${rental.id}-to-market`);
  const isOffMarket = property.status === "off_market";
  const hasMonths = useHasRentalMonths();
  return (
    <div id={endedRentalId} tabIndex={-1} className="space-y-3 rounded-lg border p-4 text-sm">
      <p>
        <strong className="font-semibold">
          Locação encerrada{rental.ending && ` em ${formatDay(rental.ending.ended_on)}`}.
        </strong>
        {isOffMarket && " O imóvel está Fora do mercado."}
      </p>
      {hasMonths && rental.ending && (
        <LastMonths propertyId={property.id} rentalId={rental.id} endedOn={rental.ending.ended_on} />
      )}
      <div className="flex flex-wrap gap-2">
        {isOffMarket && (
          <WriteButton
            isPending={isPending}
            onClick={async ({ currentTarget }) => {
              const wasSaved = await run(() => putOnMarket(property.version), "Situação alterada para Disponível.");
              if (wasSaved) focusNext(currentTarget, rentalSection());
            }}
          >
            {isPending ? "Salvando…" : "Marcar como Disponível"}
          </WriteButton>
        )}
        <ConfirmedWrite
          recordId={rental.id}
          label="Desfazer encerramento"
          pendingLabel="Desfazendo…"
          title="Desfazer o encerramento?"
          description={
            property.status === "sold"
              ? "A locação volta a valer."
              : "A locação volta a valer, e o imóvel volta para Alugado."
          }
          confirmLabel="Desfazer"
          destructive={false}
          write={() => undoEnding(rental)}
          notice="Encerramento desfeito. A locação está em vigor."
          landing={rentalSection}
          headingRef={headingRef}
        />
      </div>
    </div>
  );
}

// The rental left the ones in force, and its last months may still miss something.
function LastMonths({ propertyId, rentalId, endedOn }: { propertyId: string; rentalId: string; endedOn: string }) {
  const control = useMonthControl(propertyId, rentalId).data;
  if (!control?.is_on || control.has_removed_party) return null;
  return <p>Os meses até {formatDay(endedOn)} continuam em Locações anteriores para você completar.</p>;
}
