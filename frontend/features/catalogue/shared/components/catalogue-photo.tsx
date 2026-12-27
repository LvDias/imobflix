"use client";

import { cn } from "cn";
import { ImageOff } from "lucide-react";
import { useState } from "react";
import type { components } from "@/lib/api/schema";

// What it shows is said by what is around it.
export function CataloguePhoto({
  photo: { images },
  sizes,
  isFirst = false,
  className,
}: {
  photo: components["schemas"]["CataloguePhotoDto"];
  sizes: string;
  isFirst?: boolean;
  className?: string;
}) {
  const [failed, setFailed] = useState<string>();
  const largest = images.at(-1);
  if (!largest || failed === largest.url) {
    return (
      <span className={cn("flex items-center justify-center bg-muted text-muted-foreground", className)}>
        <ImageOff className="size-6" aria-hidden />
        <span className="sr-only">Foto indisponível</span>
      </span>
    );
  }
  return (
    // The browser asks the API directly: the image cache of Next would keep a copy.
    // eslint-disable-next-line @next/next/no-img-element
    <img
      src={largest.url}
      srcSet={images.map(({ url, width }) => `${url} ${width}w`).join(", ")}
      sizes={sizes}
      width={largest.width}
      height={largest.height}
      alt=""
      loading={isFirst ? undefined : "lazy"}
      decoding="async"
      className={cn("bg-muted object-cover", className)}
      onError={() => setFailed(largest.url)}
    />
  );
}
