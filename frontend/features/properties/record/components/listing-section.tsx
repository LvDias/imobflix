"use client";

import { useRef } from "react";
import { RecordSection } from "@/components/shared/record-section";
import { Value, Values } from "@/components/shared/values";
import { useCurrentUser } from "@/lib/session";
import type { Property, PropertyListing } from "../../shared/api/use-properties";

// Of another feature, under what the section says.
export type CaptorSlot = React.ComponentType<{
  property: Property;
  headingRef: React.RefObject<HTMLHeadingElement | null>;
}>;

// Only in an agency: for whom the owner gave the authorization, and who looks after the property.
export function ListingSection({
  listing,
  property,
  Captor,
  ...section
}: {
  id: string;
  title: string;
  listing: PropertyListing;
  // Without them, only what the team reads.
  property?: Property;
  Captor?: CaptorSlot;
}) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const isOwner = useCurrentUser().data?.workspace?.role === "owner";
  const { belongs_to, captor, is_captor } = listing;
  const isOfCaptor = belongs_to === "captor";
  return (
    <RecordSection {...section} headingRef={headingRef}>
      <Values>
        <Value label="Autorização dada a" wide>
          {!isOfCaptor ? "Imobiliária" : `${is_captor ? "Você" : (captor?.name ?? "Ninguém")}, como captador`}
        </Value>
        <Value label="Captador" wide>
          {captor ? `${captor.name}${is_captor ? " (você)" : ""}` : "Ninguém"}
        </Value>
        {isOfCaptor && is_captor && (
          <Value label="Quem vê" wide>
            {isOwner ? "Você e os administradores" : "Você, o titular e os administradores"}
          </Value>
        )}
      </Values>
      {property && Captor && <Captor property={property} headingRef={headingRef} />}
    </RecordSection>
  );
}
