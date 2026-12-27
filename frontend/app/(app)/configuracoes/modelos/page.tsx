import type { Metadata } from "next";
import { ContractTemplatesOnly } from "@/components/shared/page-permission";
import { ContractTemplatesPage } from "@/features/customers/settings/components/contract-templates-page";

export const metadata: Metadata = { title: "Modelos de contrato" };

export default function Page() {
  return (
    <ContractTemplatesOnly>
      <ContractTemplatesPage />
    </ContractTemplatesOnly>
  );
}
