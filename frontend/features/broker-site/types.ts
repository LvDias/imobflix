import type { components } from "@/lib/api/schema";

type Schemas = components["schemas"];

// What the preview may still not have (address, name and CRECI) is null in it, and always there in a public page.
export type Site = Schemas["SitePreviewDto"];
export type ListingCard = Schemas["SiteListingCardDto"];
export type Listing = Schemas["SiteListingDto"];
export type ListingPage = Schemas["SiteListingPageResponse"];
export type Look = Schemas["SiteLookDto"];
export type LookPicture = Schemas["SiteLookPictureDto"];
export type HomeBlock = Schemas["SiteHomeBlockDto"];
export type Purpose = Schemas["SitePurposeDto"];
export type Category = Schemas["SiteCategoryDto"];
export type Photo = Schemas["SitePhotoDto"];
export type SiteImage = Schemas["SiteImageDto"];
