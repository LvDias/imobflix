import type { Metadata } from "next";
import { Suspense } from "react";
import { MyDeparturePage } from "@/features/customers/departure/components/my-departure-page";

export const metadata: Metadata = { title: "Sua saída" };

export default function Page({ params }: { params: Promise<{ id: string }> }) {
  return (
    <Suspense>
      {params.then(({ id }) => (
        <MyDeparturePage key={id} id={id} />
      ))}
    </Suspense>
  );
}
