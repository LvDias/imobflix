"use client";

import { useRef, useState } from "react";
import { Button } from "@/components/ui/button";
import { useCanChangeProperty } from "@/features/customers/shared/api/use-property-access";
import { useCanSeeDocuments } from "@/features/customers/shared/components/identity-fields";
import { useDocumentSheet } from "@/features/customers/shared/components/use-lost-documents";
import { usePropertyOwners } from "../api/use-property";
import { useHasRentalMonths } from "../api/use-rental-months";
import { useRentals, type Rental, type RentalProperty } from "../api/use-rentals";
import { PropertySheet } from "./property-form";
import { RentalForm } from "./rental-form";
import { rentalSection } from "./rental-places";
import { StartControl } from "./start-control";

export function useCanChangeRentals(property: Pick<RentalProperty, "listing">) {
  const canSeeDocuments = useCanSeeDocuments();
  return useCanChangeProperty(property) && canSeeDocuments;
}

// The sheet that registers and the one of the monthly control that follows it.
export function useRegisterSheets(headingRef: React.RefObject<HTMLElement | null>) {
  return { registering: useDocumentSheet(headingRef), starting: useDocumentSheet(headingRef) };
}

export type RegisterSheets = ReturnType<typeof useRegisterSheets>;

// In the section of the rentals and, for a property only for rent, in the header. `otherwise` is for who cannot register now.
export function RegisterRental({
  property,
  variant,
  controls,
  otherwise = null,
}: {
  property: RentalProperty;
  variant?: "outline";
  // Of the section, which stays without the documents. The header has its own here.
  controls?: RegisterSheets;
  otherwise?: React.ReactNode;
}) {
  const canChange = useCanChangeRentals(property);
  const buttonRef = useRef<HTMLButtonElement>(null);
  const own = useRegisterSheets(buttonRef);
  if (!canChange) return otherwise;
  return (
    <Register
      property={property}
      variant={variant}
      buttonRef={buttonRef}
      controls={controls ?? own}
      otherwise={otherwise}
    />
  );
}

function Register({
  property,
  variant,
  buttonRef,
  controls: { registering, starting },
  otherwise,
}: {
  property: RentalProperty;
  variant: "outline" | undefined;
  buttonRef: React.RefObject<HTMLButtonElement | null>;
  controls: RegisterSheets;
  otherwise: React.ReactNode;
}) {
  const rentals = useRentals(property.id);
  const owners = usePropertyOwners(property);
  const hasMonths = useHasRentalMonths();
  const registered = useRef<Rental>(undefined);
  const [managedId, setManagedId] = useState<string>();

  // When this sheet is gone, so that the next one opens over the page and not over it.
  function land() {
    const rental = registered.current;
    if (hasMonths && rental?.management && rental.kind !== "vacation") setManagedId(rental.id);
    return rentalSection();
  }

  if (rentals.isPending) return null;
  const canRegister = rentals.data?.can_register && owners.data;
  return (
    <>
      {canRegister ? (
        <Button
          ref={buttonRef}
          variant={variant}
          className="h-11 w-fit md:h-9"
          onClick={(event) => registering.show(event.currentTarget)}
        >
          Registrar locação
        </Button>
      ) : (
        otherwise
      )}
      {/* Out of the condition: what is typed stays when a new reading takes the button away. */}
      {owners.data && (
        <PropertySheet
          title="Registrar locação"
          data={owners.data}
          reload={async () => (await owners.refetch({ throwOnError: true })).data}
          control={registering}
        >
          {({ onSaved, ...props }) => (
            <RentalForm
              {...props}
              property={property}
              onRegistered={(rental) => {
                registered.current = rental;
              }}
              onSaved={() => onSaved(land)}
            />
          )}
        </PropertySheet>
      )}
      {managedId && <StartControl key={managedId} propertyId={property.id} rentalId={managedId} control={starting} />}
    </>
  );
}
