import type { Metadata } from "next";
import { Suspense } from "react";
import { MemberDeparturePage } from "@/features/customers/departure/components/member-departure-page";

export const metadata: Metadata = { title: "Saída da imobiliária" };

export default function Page({ params }: { params: Promise<{ id: string }> }) {
  return (
    <Suspense>
      {params.then(({ id }) => (
        <MemberDeparturePage key={id} id={id} />
      ))}
    </Suspense>
  );
}
