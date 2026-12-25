"use client";

import { CircleAlert } from "lucide-react";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { formatDay } from "@/features/customers/shared/components/dates";
import { useRentals, type RentalProperty } from "../api/use-rentals";
import { GoOnWithoutEnd } from "./rental-actions";
import { useCanChangeRentals } from "./register-rental";
import { rentalEndId, rentalEndPlace } from "./rental-places";
import { useRentalSheetControls, useRentalSheets } from "./rental-sheets";

// At the top of the record, until somebody says what happened.
export function RentalEndAlert({ property }: { property: RentalProperty }) {
  const controls = useRentalSheetControls(rentalEndPlace);
  return useCanChangeRentals(property) && property.purpose !== "sale" ? (
    <EndPassed property={property} controls={controls} />
  ) : null;
}

function EndPassed({
  property,
  controls,
}: {
  property: RentalProperty;
  controls: ReturnType<typeof useRentalSheetControls>;
}) {
  const rental = useRentals(property.id).data?.rows.find(({ state }) => state === "end_passed");
  const { open, sheets } = useRentalSheets(property, controls);
  return (
    <div id={rental && rentalEndId} tabIndex={-1} className="empty:hidden">
      {rental?.ends_on && (
        <Alert role="note">
          <CircleAlert aria-hidden />
          <AlertDescription className="gap-3 text-foreground">
            <p>
              <strong className="font-semibold">O prazo da locação terminou em {formatDay(rental.ends_on)}.</strong> Ela
              continua em vigor até você dizer o que aconteceu.
            </p>
            <div className="flex flex-wrap gap-2">
              {rental.can_renew && (
                <Button className="h-11 md:h-9" onClick={(event) => open("renewing", rental, event.currentTarget)}>
                  Renovar
                </Button>
              )}
              {rental.can_go_on_without_end && (
                <GoOnWithoutEnd propertyId={property.id} rental={rental} headingRef={rentalEndPlace} />
              )}
              {rental.can_end && (
                <Button
                  variant="outline"
                  className="h-11 md:h-9"
                  onClick={(event) => open("ending", rental, event.currentTarget)}
                >
                  Encerrar
                </Button>
              )}
            </div>
          </AlertDescription>
        </Alert>
      )}
      {sheets}
    </div>
  );
}
