"use client";

import { useSignature } from "@/features/profile/components/use-signature";
import { AdTextsSection } from "@/features/properties/record/components/ad-texts-section";
import type { Property } from "@/features/properties/shared/api/use-properties";
import { useCurrentUser } from "@/lib/session";

type Section = { id: string; title: string; property: Property };

export function AdTexts({ id, title, property }: Section) {
  const isOn = useCurrentUser().data?.ad_texts_enabled === true;
  return isOn ? <Signed {...{ id, title, property }} /> : null;
}

function Signed(section: Section) {
  return <AdTextsSection {...section} signature={useSignature()?.signature} />;
}
