"use client";

import { useRef } from "react";
import { shownElement } from "@/components/shared/shown-element";
import { Button } from "@/components/ui/button";
import { usePropertyAccess } from "@/features/customers/shared/api/use-property-access";
import { useCanSeeDocuments } from "@/features/customers/shared/components/identity-fields";
import { useSheet } from "@/features/customers/shared/components/use-sheet";
import { usePropertyOwners } from "../api/use-property";
import { useRentals, type RentalProperty } from "../api/use-rentals";
import { PropertySheet } from "./property-form";
import { RentalForm } from "./rental-form";

export const rentalSectionId = "locacao";
const section = () => shownElement(`#${rentalSectionId}`);

export function useCanChangeRentals() {
  const canSeeDocuments = useCanSeeDocuments();
  return usePropertyAccess().canWrite && canSeeDocuments;
}

// In the section of the rentals and, for a property only for rent, in the header. `otherwise` is for who cannot register now.
export function RegisterRental({
  property,
  variant,
  otherwise = null,
}: {
  property: RentalProperty;
  variant?: "outline";
  otherwise?: React.ReactNode;
}) {
  const canChange = useCanChangeRentals();
  return canChange ? <Register property={property} variant={variant} otherwise={otherwise} /> : otherwise;
}

function Register({
  property,
  variant,
  otherwise,
}: {
  property: RentalProperty;
  variant?: "outline";
  otherwise: React.ReactNode;
}) {
  const buttonRef = useRef<HTMLButtonElement>(null);
  const registering = useSheet(buttonRef);
  const rentals = useRentals(property.id);
  const owners = usePropertyOwners(property);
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
          {({ onSaved, ...props }) => <RentalForm {...props} property={property} onSaved={() => onSaved(section)} />}
        </PropertySheet>
      )}
    </>
  );
}
