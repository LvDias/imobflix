"use client";

import { Button } from "@/components/ui/button";
import { usePropertyOwners } from "../api/use-property";
import type { RentalProperty } from "../api/use-rentals";
import { useCanChangeRentals } from "./register-rental";
import { rentalSection } from "./rental-places";

// In the header of a property only for rent, while no rental can be registered there: what is missing, and the way to it.
export function RentalStep({ property }: { property: RentalProperty }) {
  const canChange = useCanChangeRentals();
  return (
    <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
      {canChange && <MissingOwner property={property} />}
      <Button variant="outline" className="h-11 w-fit md:h-9" onClick={() => rentalSection()?.focus()}>
        Ir para Locação
      </Button>
    </div>
  );
}

function MissingOwner({ property }: { property: RentalProperty }) {
  const { data } = usePropertyOwners(property);
  if (!data || data.owners.some(({ is_removed }) => !is_removed)) return null;
  return <p className="text-sm text-muted-foreground">Para registrar a locação, adicione antes o proprietário.</p>;
}
