import type { components } from "@/lib/api/schema";

export const propertyFileKinds: Record<components["schemas"]["PropertyDocumentKindDto"], string> = {
  registry_record: "Matrícula",
  property_tax: "IPTU",
  floor_plan: "Planta",
  other: "Outro",
};
