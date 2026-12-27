"use client";

import { useState } from "react";
import { ImageOff } from "lucide-react";
import { cn } from "cn";
import type { SiteImage } from "../types";

type SitePhotoProps = {
  images: SiteImage[];
  alt: string;
  sizes: string;
  // The widest copy that this place needs.
  upTo?: number;
  isFirst?: boolean;
  className?: string;
  // In the place of a photo that does not come.
  fallback?: React.ReactNode;
};

export function SitePhoto({ images, alt, sizes, upTo = 1920, isFirst = false, className, fallback }: SitePhotoProps) {
  const [failed, setFailed] = useState<string>();
  const fitting = images.filter((image) => image.width <= upTo);
  const copies = fitting.length ? fitting : images.slice(0, 1);
  const largest = copies.at(-1);
  if (!largest) return null;
  if (failed === largest.url) {
    if (fallback) return fallback;
    return (
      <span className={cn("flex flex-col items-center justify-center gap-2 bg-muted p-4 text-center text-sm", className)}>
        <ImageOff className="size-6" aria-hidden />
        Foto indisponível
      </span>
    );
  }
  const failure = () => setFailed(largest.url);
  return (
    // eslint-disable-next-line @next/next/no-img-element
    <img
      // It may have failed before this code arrived.
      ref={(image) => {
        if (image?.complete && image.naturalWidth === 0) failure();
      }}
      src={largest.url}
      srcSet={copies.map((image) => `${image.url} ${image.width}w`).join(", ")}
      sizes={sizes}
      width={largest.width}
      height={largest.height}
      alt={alt}
      loading={isFirst ? undefined : "lazy"}
      fetchPriority={isFirst ? "high" : undefined}
      decoding="async"
      className={cn("bg-muted object-cover", className)}
      onError={failure}
    />
  );
}
