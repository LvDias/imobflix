"use client";

import { useQueryClient } from "@tanstack/react-query";
import { useEffect } from "react";
import { useAccessWatch } from "@/components/shared/use-access-watch";
import { dropFinanceLeftBehind, forgetLostBooks, isOfFinance, readFinanceAgain } from "../api/forget-finance";

const finance = { isOfArea: isOfFinance, drop: dropFinanceLeftBehind, readAgain: readFinanceAgain };

export function FinanceWatch() {
  const queryClient = useQueryClient();
  useAccessWatch(finance);
  useEffect(() => forgetLostBooks(queryClient), [queryClient]);
  return null;
}
