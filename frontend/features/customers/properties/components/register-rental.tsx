"use client";

import { useRef } from "react";
import { Button } from "@/components/ui/button";
import { useCanChangeProperty } from "@/features/customers/shared/api/use-property-access";
import { useCanSeeDocuments } from "@/features/customers/shared/components/identity-fields";
import { useDocumentSheet, type DocumentSheet } from "@/features/customers/shared/components/use-lost-documents";
import { usePropertyOwners } from "../api/use-property";
import { useRentals, type RentalProperty } from "../api/use-rentals";
import { PropertySheet } from "./property-form";
import { RentalForm } from "./rental-form";
import { rentalSection } from "./rental-places";

export function useCanChangeRentals(property: Pick<RentalProperty, "listing">) {
  const canSeeDocuments = useCanSeeDocuments();
  return useCanChangeProperty(property) && canSeeDocuments;
}

// In the section of the rentals and, for a property only for rent, in the header. `otherwise` is for who cannot register now.
export function RegisterRental({
  property,
  variant,
  control,
  otherwise = null,
}: {
  property: RentalProperty;
  variant?: "outline";
  // Of the section, which stays without the documents. The header has its own here.
  control?: DocumentSheet;
  otherwise?: React.ReactNode;
}) {
  const canChange = useCanChangeRentals(property);
  const buttonRef = useRef<HTMLButtonElement>(null);
  const own = useDocumentSheet(buttonRef);
  if (!canChange) return otherwise;
  return (
    <Register
      property={property}
      variant={variant}
      buttonRef={buttonRef}
      registering={control ?? own}
      otherwise={otherwise}
    />
  );
}

function Register({
  property,
  variant,
  buttonRef,
  registering,
  otherwise,
}: {
  property: RentalProperty;
  variant: "outline" | undefined;
  buttonRef: React.RefObject<HTMLButtonElement | null>;
  registering: DocumentSheet;
  otherwise: React.ReactNode;
}) {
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
          {({ onSaved, ...props }) => <RentalForm {...props} property={property} onSaved={() => onSaved(rentalSection)} />}
        </PropertySheet>
      )}
    </>
  );
}
