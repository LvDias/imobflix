import type { Metadata } from "next";
import { Suspense } from "react";
import { ListPage } from "@/features/catalogue/list/components/list-page";

export const metadata: Metadata = { title: "Catálogo" };

export default function Page() {
  return (
    <Suspense>
      <ListPage />
    </Suspense>
  );
}
