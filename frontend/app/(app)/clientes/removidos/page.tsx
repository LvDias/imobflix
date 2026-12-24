import type { Metadata } from "next";
import { Suspense } from "react";
import { WhoLeftHint } from "@/features/customers/departure/components/member-departures-link";
import { RemovedPage } from "@/features/customers/privacy/components/removed-page";

export const metadata: Metadata = { title: "Clientes removidos" };

export default function Page() {
  return (
    <Suspense>
      <RemovedPage>
        <WhoLeftHint />
      </RemovedPage>
    </Suspense>
  );
}
