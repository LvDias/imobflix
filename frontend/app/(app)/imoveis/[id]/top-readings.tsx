"use client";

import { useLayoutEffect } from "react";
import { isAwaited } from "@/components/shared/just-read";
import { useRecordDeals } from "@/features/customers/board/api/use-record-deals";
import { useAuthorizationSituation, useEarlySituation } from "@/features/customers/properties/api/use-authorizations";
import { useProfile } from "@/features/profile/api/use-profile";
import { propertyAlbum } from "@/features/properties/record/api/photo-album";
import { usePhotos } from "@/features/properties/record/api/use-photos";
import type { TopReadingsSlot } from "@/features/properties/record/components/property-page";
import { useCanEditProperty } from "@/features/properties/shared/api/use-properties";
import { hasSale } from "@/features/properties/shared/options";

// What the notices of "Enviar no WhatsApp" and "Este imóvel tem um negócio fechado" say, and the list of the photos (not
// the images): read together with the property.
export function TopReadings({ id, property, isAllowed, onRead }: React.ComponentProps<TopReadingsSlot>) {
  const profile = useProfile();
  const isErased = Boolean(property?.anonymized_at);
  // It goes out also for one with its data erased: nobody knows it before the property comes.
  useEarlySituation(id, isAllowed && !property);
  const situation = useAuthorizationSituation({ id, version: property?.version }, isAllowed && !isErased);
  const deals = useRecordDeals({ property_id: id }, isAllowed);
  const photos = usePhotos(propertyAlbum(id), isAllowed);
  const canEdit = useCanEditProperty(property ?? {});
  const isSent = property?.status === "available" && !isErased;
  const maySell = property && canEdit && hasSale(property.purpose) && property.status !== "sold" && !isErased;
  const isRead =
    Boolean(property) &&
    !(isSent && (isAwaited(profile) || isAwaited(situation))) &&
    !(maySell && isAwaited(deals)) &&
    !(!isErased && isAwaited(photos));
  // Before the page is painted: what was already read is shown at once.
  useLayoutEffect(() => {
    if (isRead) onRead();
  }, [isRead, onRead]);
  return null;
}
