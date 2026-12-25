"use client";

import { MenuCount } from "@/components/shared/menu-count";
import { useCanSeeDocuments } from "@/features/customers/shared/components/identity-fields";
import { useMonthNotices } from "../api/use-due-rentals";
import { useHasRentalMonths } from "../api/use-rental-months";

// The same reading as "Aluguéis em atraso" of Início. Without the months of the rentals it asks for nothing.
export function LateRentsCount() {
  const canSee = [useHasRentalMonths(), useCanSeeDocuments()].every(Boolean);
  const { data } = useMonthNotices("late");
  return <MenuCount count={canSee ? data?.total : undefined} />;
}
