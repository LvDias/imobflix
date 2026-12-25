import type { Metadata } from "next";
import { Suspense } from "react";
import { brandName } from "@/lib/brand";

export const metadata: Metadata = {
  title: { template: `%s · Financeiro · ${brandName}`, default: "Financeiro" },
};

export default function Layout({ children }: { children: React.ReactNode }) {
  return <Suspense>{children}</Suspense>;
}
