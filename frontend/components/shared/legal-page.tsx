import Link from "next/link";
import { brandName } from "@/lib/brand";
import { legalVersion } from "@/lib/legal";
import { PageHeader } from "./page-header";
import { SupportContact } from "./support-contact";

export function LegalPage({ title, other }: { title: string; other: { label: string; href: string } }) {
  return (
    <>
      <PageHeader title={title} description={`Versão ${legalVersion.number}, de ${legalVersion.date}.`} />
      <p>Texto provisório. A versão final será publicada antes da abertura do {brandName}.</p>
      <div className="space-y-2 border-t pt-6">
        <p>
          Leia também:{" "}
          <Link href={other.href} className="text-primary underline">
            {other.label}
          </Link>
        </p>
        <p>
          Dúvidas? <SupportContact />
        </p>
      </div>
    </>
  );
}
