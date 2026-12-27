import { cn } from "cn";
import { creciOf, nameOf } from "../text";
import type { Site } from "../types";
import { SitePhoto } from "./site-photo";

const initialsOf = (name: string) => {
  const words = name.split(/\s+/).filter(Boolean);
  return [words[0], words.length > 1 ? words.at(-1) : undefined].map((word) => word?.[0]?.toUpperCase()).join("");
};

export function Face({ site, isLarge = false }: { site: Pick<Site, "name" | "portrait">; isLarge?: boolean }) {
  const size = isLarge ? "size-24" : "size-12";
  const initials = (
    <span aria-hidden className={cn("grid shrink-0 place-items-center rounded-full bg-secondary font-semibold", size)}>
      {initialsOf(nameOf(site))}
    </span>
  );
  if (!site.portrait.length) return initials;
  return (
    <SitePhoto
      images={site.portrait}
      alt=""
      upTo={160}
      sizes={isLarge ? "96px" : "48px"}
      className={cn("shrink-0 rounded-full", size)}
      fallback={initials}
    />
  );
}

// The title and the number after the name are required in all advertising: never cut, and each one whole in its line.
export function Creci({ site, className }: { site: Pick<Site, "creci">; className?: string }) {
  const { title, number } = creciOf(site);
  return (
    <span className={cn("block text-sm", className)}>
      {title && `${title} · `}
      <span className="inline-block">{number}</span>
    </span>
  );
}

export function Identity({ site }: { site: Pick<Site, "name" | "creci"> }) {
  return (
    <span className="min-w-0 flex-[1_1_8rem] leading-tight">
      <span className="site-display block text-xl">{nameOf(site)}</span>
      <Creci site={site} />
    </span>
  );
}
