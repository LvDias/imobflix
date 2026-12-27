import Link from "next/link";
import { cn } from "cn";
import type { SiteLinks } from "../links";
import type { LookPicture as Picture } from "../types";
import { SitePhoto } from "./site-photo";

type LookPictureProps = {
  picture: Picture;
  // Of the photo of the broker. The one of a property has its title.
  name: string;
  links: SiteLinks;
  sizes: string;
  isFirst?: boolean;
  className?: string;
  photoClassName?: string;
};

// A photo of a property always says which one it is, and leads to it.
export function LookPicture({ picture, name, links, sizes, isFirst, className, photoClassName }: LookPictureProps) {
  const { images, listing } = picture;
  const photo = (
    <SitePhoto
      images={images}
      alt={listing ? "" : `Foto de ${name}`}
      sizes={sizes}
      isFirst={isFirst}
      className={cn("block w-full", photoClassName)}
    />
  );
  if (!listing) return <div className={className}>{photo}</div>;
  return (
    <Link href={links.listing(listing.slug)} prefetch={false} className={cn("group block", className)}>
      {photo}
      <span className="mt-2 block font-semibold decoration-(--site-accent) decoration-2 underline-offset-[0.2em] group-hover:underline">
        {listing.title}
      </span>
    </Link>
  );
}
