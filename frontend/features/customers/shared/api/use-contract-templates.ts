import { useQuery } from "@tanstack/react-query";
import { api } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { useCurrentUser } from "@/lib/session";
import { answer } from "./answer";

type Schemas = components["schemas"];
export type ContractTemplate = Schemas["ContractTemplateDto"];
export type ListedTemplate = Schemas["ListedContractTemplateDto"];

export const templatesKey = ["customers", "contract-templates"];
export const templateKey = (id: string) => [...templatesKey, id];

export const templateKindLabels: Record<Schemas["TemplateKindDto"], string> = {
  contract: "Contrato",
  authorization: "Autorização",
};

export const useHasContractTemplates = () => useCurrentUser().data?.contract_templates_enabled === true;
export const useHasExtraFields = () => useCurrentUser().data?.contract_extra_fields_enabled === true;

export const readTemplates = (signal?: AbortSignal) => answer(api.GET("/api/contract-templates", { signal }));

export function useContractTemplates() {
  return useQuery({ queryKey: templatesKey, queryFn: ({ signal }) => readTemplates(signal) });
}

export function useContractTemplate(id: string) {
  return useQuery({
    queryKey: templateKey(id),
    queryFn: ({ signal }) => answer(api.GET("/api/contract-templates/{id}", { params: { path: { id } }, signal })),
    enabled: id !== "",
    gcTime: 0,
  });
}
