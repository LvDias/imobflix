"use client";

import { useQueryClient } from "@tanstack/react-query";
import { useEffect } from "react";
import { forgetContacts, onErasure } from "../api/erasure";

export function ErasureWatch() {
  const queryClient = useQueryClient();
  useEffect(() => onErasure((ids) => forgetContacts(queryClient, ids)), [queryClient]);
  return null;
}
