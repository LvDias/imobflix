"use client";

import { useAssistant } from "@/features/assistant/api/use-assistant";
import { PlanPage } from "@/features/billing/components/plan-page";

export function Plan() {
  const { data: assistant } = useAssistant();
  return <PlanPage assistantPercent={assistant?.status === "on" ? assistant.used_percent : null} />;
}
