"use client";

import { LabelsSection } from "./labels-section";
import { PageFrame } from "./page-frame";
import { StagesSection } from "./stages-section";

export function FunnelPage() {
  return (
    <PageFrame title="Funil e etiquetas" permission="customer:read">
      <StagesSection />
      <StagesSection funnel="rent" />
      <LabelsSection />
    </PageFrame>
  );
}
