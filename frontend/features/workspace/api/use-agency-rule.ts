import { keepPreviousData, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { keptForReturn } from "@/components/shared/kept-for-return";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { peopleKey } from "./use-people";

type Schemas = components["schemas"];
export type AgencyRule = Schemas["AgencyRuleDto"];
export type RuleTerms = Schemas["RuleTermsDto"];
export type RuleAcceptance = Schemas["RuleAcceptanceDto"];
export type AcceptedRule = Schemas["AcceptedRuleDto"];

export const acceptedRulesPerPage = 20;

// Of the people, so that it leaves with them when the access changes.
const ruleKey = [...peopleKey, "agency-rule"];
const acceptedKey = ["accepted-rules"];

export function useAgencyRule() {
  return useQuery({
    queryKey: ruleKey,
    ...keptForReturn,
    queryFn: async () => {
      const { data, error, response } = await api.GET("/api/agency-rule");
      if (!data) throw new ApiError(response, error);
      return data.data;
    },
  });
}

function useRuleMutation<Variables>(send: (variables: Variables) => Promise<AgencyRule>) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: send,
    onSuccess: (rule) => {
      client.setQueryData(ruleKey, rule);
      void client.invalidateQueries({ queryKey: acceptedKey });
    },
  });
}

export function useUpdateHoldDays() {
  return useRuleMutation(async (hold_days: number) => {
    const { data, error, response } = await api.PUT("/api/agency-rule", { body: { hold_days } });
    if (!data) throw new ApiError(response, error);
    return data.data;
  });
}

export function useAcceptRule() {
  return useRuleMutation(async (body: Schemas["RuleAnswerBody"]) => {
    const { data, error, response } = await api.POST("/api/agency-rule/acceptances", { body });
    if (!data) throw new ApiError(response, error);
    return data.data;
  });
}

export const ruleChanged = (error: unknown) =>
  error instanceof ApiError &&
  error.status === 422 &&
  (error.detail?.field === "text_version" || error.detail?.field === "hold_days");

export const ruleConflict = (error: unknown) =>
  error instanceof ApiError && error.status === 409 && error.detail?.code !== "refused";

export function useAcceptedRules(page: number) {
  return useQuery({
    queryKey: [...acceptedKey, page],
    queryFn: async () => {
      const { data, error, response } = await api.GET("/api/me/rule-acceptances", {
        params: { query: { page, per_page: acceptedRulesPerPage } },
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    placeholderData: keepPreviousData,
  });
}
