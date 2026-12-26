import { useBackToList } from "@/components/shared/back-to-list";
import { useSheetPlace } from "@/components/shared/form-sheet";

export const dealsPath = "/negocios";

export function useBackToDeals() {
  const { onClick, leave } = useBackToList(dealsPath);
  const placeOf = useSheetPlace();
  // The page was already left: the address is of another one.
  return { onClick, leave: () => void (placeOf() !== "hidden" && leave()) };
}
