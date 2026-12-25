"use client";

import { useAccessWatch } from "@/components/shared/use-access-watch";
import { dropCustomersLeftBehind, isOfCustomers, readCustomersAgain } from "../api/forget-customers";

const customers = { isOfArea: isOfCustomers, drop: dropCustomersLeftBehind, readAgain: readCustomersAgain };

export function CustomersWatch() {
  useAccessWatch(customers);
  return null;
}
