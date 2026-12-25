"use client";

import { useEffect, useEffectEvent, useRef } from "react";
import type { DocumentSheet } from "@/features/customers/shared/components/use-lost-documents";
import { useMonthControl } from "../api/use-rental-months";
import { ControlSheet } from "./rental-months";
import { monthsHeading, rentalSection } from "./rental-places";

// Right after a rental that the person manages: without the control, nothing of it shows in "Aluguéis do mês" nor as late.
export function StartControl({
  propertyId,
  rentalId,
  control,
}: {
  propertyId: string;
  rentalId: string;
  control: DocumentSheet;
}) {
  const { data } = useMonthControl(propertyId, rentalId);
  const canStart = Boolean(data?.can_change && data.is_managed && !data.is_on);
  const wasOffered = useRef(false);
  const landing = () => monthsHeading(rentalId).find() ?? rentalSection();
  const offer = useEffectEvent(() => {
    const section = rentalSection();
    // Only once, and not over what the person went on to while it was read.
    if (wasOffered.current || !section || document.activeElement !== section) return;
    wasOffered.current = true;
    control.show(section);
    control.landOn(landing);
  });
  useEffect(() => {
    if (canStart) offer();
  }, [canStart]);
  return (
    <ControlSheet
      propertyId={propertyId}
      rentalId={rentalId}
      description="A locação já está salva. Se preferir, feche e ligue o controle depois, em Meses."
      control={control}
      landing={landing}
    />
  );
}
