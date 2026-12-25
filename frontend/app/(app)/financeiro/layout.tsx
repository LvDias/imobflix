import type { Metadata } from "next";
import { Suspense } from "react";
import { LoadingRows } from "@/components/shared/loading-rows";
import { brandName } from "@/lib/brand";

export const metadata: Metadata = {
  title: { template: `%s · Financeiro · ${brandName}`, default: "Financeiro" },
};

export default function Layout({ children }: { children: React.ReactNode }) {
  // The menu does not load it ahead, so the first visit may wait for the code of the page.
  return <Suspense fallback={<LoadingRows rows={6} />}>{children}</Suspense>;
}
