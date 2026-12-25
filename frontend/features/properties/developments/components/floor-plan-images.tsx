"use client";

import { useRef } from "react";
import { FormSheet } from "@/components/shared/form-sheet";
import { stopSending } from "../../record/components/photo-upload";
import { AlbumPhotos } from "../../record/components/photos-section";
import { floorPlanAlbum } from "../api/albums";
import { usePropertyPermissions } from "../../shared/api/use-properties";
import { useDevelopmentWrites, type FloorPlan } from "../api/use-developments";

export function FloorPlanImages({
  developmentId,
  plan,
  onOpenChange,
  ...sheet
}: {
  developmentId: string;
  plan: FloorPlan;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onCloseAutoFocus: (event: Event) => void;
}) {
  const { canWrite } = usePropertyPermissions();
  const { refresh } = useDevelopmentWrites();
  const titleRef = useRef<HTMLHeadingElement>(null);
  const album = floorPlanAlbum(developmentId, plan);
  return (
    <FormSheet
      {...sheet}
      title={`Imagens da planta ${plan.name}`}
      onOpenChange={(next) => {
        onOpenChange(next);
        // One that got ready meanwhile may be the cover in the list.
        if (!next) void refresh(developmentId);
      }}
      startsAtTitle
      roomy
      question={stopSending(album)}
      titleRef={titleRef}
    >
      <div className="space-y-4">
        <AlbumPhotos key={plan.id} album={album} canWrite={canWrite} headingRef={titleRef} />
      </div>
    </FormSheet>
  );
}
