"use client";

import { useState } from "react";
import { shownElement } from "@/components/shared/shown-element";
import { useSheet } from "@/features/customers/shared/components/use-sheet";
import { usePropertyOwners } from "../api/use-property";
import { useRentals, type Rental, type RentalProperty } from "../api/use-rentals";
import { Gone, PropertySheet } from "./property-form";
import { endedRentalId, rentalSection } from "./rental-places";
import { EndRentalForm, RenewForm } from "./rental-end-forms";
import { RentAdjustmentForm } from "./rent-adjustment-form";
import { RentalForm } from "./rental-form";

export type RentalSheet = "adjusting" | "correcting" | "renewing" | "ending";

// Out of the list of the rentals: what is typed stays when a new reading takes the button, or the row, away.
export function useRentalSheets(property: RentalProperty, headingRef: React.RefObject<HTMLElement | null>) {
  const query = useRentals(property.id);
  const owners = usePropertyOwners(property);
  const adjusting = useSheet(headingRef);
  const correcting = useSheet(headingRef);
  const renewing = useSheet(headingRef);
  const ending = useSheet(headingRef);
  const [chosen, setChosen] = useState<Rental>();

  async function reload() {
    const { data } = await query.refetch({ throwOnError: true });
    const rental = data?.rows.find(({ id }) => id === chosen?.id);
    if (data && !rental) throw new Gone("Esta locação não existe mais. O que você digitou não foi salvo.");
    return rental;
  }

  function open(sheet: RentalSheet, rental: Rental, opener: HTMLElement) {
    setChosen(rental);
    ({ adjusting, correcting, renewing, ending })[sheet].show(opener);
  }

  const sheets = chosen && (
    <>
      <PropertySheet key={`adjusting ${chosen.id}`} title="Reajustar aluguel" data={chosen} reload={reload} control={adjusting}>
        {(props) => <RentAdjustmentForm {...props} propertyId={property.id} />}
      </PropertySheet>
      {owners.data && (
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
      <PropertySheet key={`renewing ${chosen.id}`} title="Renovar locação" data={chosen} reload={reload} control={renewing}>
        {({ onSaved, ...props }) => (
          <RenewForm {...props} propertyId={property.id} onSaved={() => onSaved(rentalSection)} />
        )}
      </PropertySheet>
      <PropertySheet key={`ending ${chosen.id}`} title="Encerrar locação" data={chosen} reload={reload} control={ending}>
        {({ onSaved, ...props }) => (
          <EndRentalForm
            {...props}
            propertyId={property.id}
            isSold={property.status === "sold"}
            onSaved={() => onSaved(() => shownElement(`#${endedRentalId}`) ?? rentalSection())}
          />
        )}
      </PropertySheet>
    </>
  );
  return { open, sheets };
}
