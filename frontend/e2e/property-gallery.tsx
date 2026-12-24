"use client";

import { PageHeader } from "@/components/shared/page-header";
import { OwnersSection } from "@/features/customers/properties/components/owners-section";
import { RegistryNumberSection } from "@/features/customers/properties/components/registry-number-section";

const property = { id: "imovel", version: 1 };

export function PropertyGallery() {
  return (
    <div className="space-y-6">
      <PageHeader title="Seções do imóvel" description="Só existe na compilação dos testes." />
      <OwnersSection id="proprietarios" title="Proprietários" property={property} />
      <RegistryNumberSection id="matricula" title="Matrícula" property={property} />
    </div>
  );
}
