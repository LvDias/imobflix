"use client";

import { useRef, useState } from "react";
import { FormSheet } from "@/components/shared/form-sheet";
import { Button } from "@/components/ui/button";
import { stopSending } from "../../record/components/photo-upload";
import { AlbumPhotos } from "../../record/components/photos-section";
import { floorPlanAlbum } from "../api/albums";
import { useDevelopmentWrites, type FloorPlan } from "../api/use-developments";

export function FloorPlanImages({ developmentId, plan }: { developmentId: string; plan: FloorPlan }) {
  const { refresh } = useDevelopmentWrites();
  const [open, setOpen] = useState(false);
  const contentRef = useRef<HTMLDivElement>(null);
  const album = floorPlanAlbum(developmentId, plan);
  return (
    <FormSheet
      title={`Imagens da planta ${plan.name}`}
      open={open}
      onOpenChange={(next) => {
        setOpen(next);
        // One that got ready meanwhile may be the cover in the list.
        if (!next) void refresh(developmentId);
      }}
      startsAtTitle
      roomy
      question={stopSending(album)}
      trigger={
        <Button variant="outline" className="h-11 md:h-9">
          Imagens ({plan.photos_count})<span className="sr-only"> {plan.name}</span>
        </Button>
      }
    >
      <div ref={contentRef} tabIndex={-1} className="space-y-4">
        <AlbumPhotos album={album} headingRef={contentRef} />
      </div>
    </FormSheet>
  );
}
