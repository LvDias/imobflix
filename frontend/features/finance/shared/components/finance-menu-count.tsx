"use client";

import { MenuCount } from "@/components/shared/menu-count";
import { allBooks, useChargeCount } from "../api/use-counts";

export function FinanceMenuCount() {
  return <MenuCount count={useChargeCount(allBooks).data} />;
}
