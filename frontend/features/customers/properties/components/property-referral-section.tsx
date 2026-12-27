"use client";

import { ReferralBlock } from "@/features/customers/contacts/components/referral-section";
import { useCanChangeProperty } from "@/features/customers/shared/api/use-property-access";
import type { components } from "@/lib/api/schema";
import type { Property } from "../api/use-property";
import { useNewPersonOrigin } from "./new-person-origin";

type Section = {
  id: string;
  title: string;
  property: Property & Pick<components["schemas"]["PropertyDto"], "has_referrals">;
};

export function PropertyReferralSection({ property, ...section }: Section) {
  const canChange = useCanChangeProperty(property);
  // Who may change the owners.
  const { captorsOnly } = useNewPersonOrigin(property);
  if (!property.has_referrals) return null;
  const { id, version } = property;
  return <ReferralBlock {...section} referred={{ kind: "property", id, version }} canEdit={canChange && !captorsOnly} />;
}
