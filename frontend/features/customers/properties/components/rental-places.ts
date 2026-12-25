import { shownElement } from "@/components/shared/shown-element";

export const endedRentalId = "locacao-encerrada";
export const rentalEndId = "locacao-prazo";
export const rentalSection = () => shownElement("#locacao");

const monthsId = (rentalId: string) => `meses-${rentalId}`;
export const monthsHeading = (rentalId: string) => ({ id: monthsId(rentalId), find: () => shownElement(`#${monthsId(rentalId)}`) });

// The alert of the end, or the section once somebody answered it, here or in another tab.
export const rentalEndPlace: React.RefObject<HTMLElement | null> = {
  get current() {
    return shownElement(`#${rentalEndId}`) ?? rentalSection();
  },
};
