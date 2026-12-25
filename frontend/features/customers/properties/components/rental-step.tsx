"use client";

import { shownElement } from "@/components/shared/shown-element";
import { Button } from "@/components/ui/button";
import { usePropertyOwners } from "../api/use-property";
import type { RentalProperty } from "../api/use-rentals";
import { useCanChangeRentals } from "./register-rental";
import { rentalSection } from "./rental-places";

export function OwnerFirst() {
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

// In the header of a property only for rent, while no rental can be registered there: what is missing, or the section.
export function RentalStep({ property }: { property: RentalProperty }) {
  return useCanChangeRentals(property) ? <OwnerOrSection property={property} /> : <ToSection />;
}

function OwnerOrSection({ property }: { property: RentalProperty }) {
  const { data, isPending } = usePropertyOwners(property);
  if (isPending) return null;
  return data && data.owners.every(({ is_removed }) => is_removed) ? <OwnerFirst /> : <ToSection />;
}

function ToSection() {
  return (
    <Button variant="outline" className="h-11 w-fit md:h-9" onClick={() => rentalSection()?.focus()}>
      Ir para Locação
    </Button>
  );
}
