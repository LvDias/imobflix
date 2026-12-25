import {
  ArrowLeftRight,
  BriefcaseBusiness,
  Building2,
  ConciergeBell,
  Crown,
  Fence,
  House,
  HousePlus,
  KeyRound,
  LandPlot,
  Layers,
  MapPinned,
  Sofa,
  Sprout,
  SquareDashed,
  Store,
  Tag,
  Tractor,
  Trees,
  Warehouse,
  type LucideIcon,
} from "lucide-react";
import type { Category, Purpose } from "./options";

export const purposeIcons: Record<Purpose, LucideIcon> = { sale: Tag, rent: KeyRound, sale_and_rent: ArrowLeftRight };

// One for each, never the same twice.
export const categoryIcons: Record<Category, LucideIcon> = {
  apartment: Building2,
  studio: Sofa,
  flat: ConciergeBell,
  loft: Warehouse,
  penthouse: Crown,
  house: House,
  townhouse: HousePlus,
  condominium_house: Fence,
  office: BriefcaseBusiness,
  store: Store,
  floor_slab: Layers,
  commercial_point: MapPinned,
  lot: LandPlot,
  land: SquareDashed,
  smallholding: Trees,
  country_place: Sprout,
  farm: Tractor,
};
