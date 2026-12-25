import type { Metadata } from "next";
import { Suspense } from "react";
import { LegalOfVersion } from "@/components/shared/legal-document";

export const metadata: Metadata = { title: "Termos de uso" };

export default function Page({ params }: { params: Promise<{ versao: string }> }) {
  return (
    <Suspense>
      {params.then(({ versao }) => (
        <LegalOfVersion document="terms" number={versao} />
      ))}
    </Suspense>
  );
}
