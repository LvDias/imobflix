"use client";

import { PageNotFound } from "@/components/shared/page-not-found";
import { useTabTitle } from "@/components/shared/use-tab-title";

// For notFound() in a page: the layout of these pages already draws the shell.
export default function NotFound() {
  useTabTitle("Página não encontrada");
  return <PageNotFound />;
}
