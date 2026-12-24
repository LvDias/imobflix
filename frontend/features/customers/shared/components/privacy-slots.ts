import type { SheetControl } from "./use-sheet";

import type { Origin } from "../api/use-ownership";

export type Person = { id: string; name: string };

export type MergeSheetType = React.ComponentType<{
  contact: Person;
  other?: Person;
  sheet: SheetControl["sheet"];
}>;

export type PrivacyActionsType = React.ComponentType<{
  contact: Person & { origin?: Origin | null };
  mergeWith: (Person & { opener?: HTMLElement }) | undefined;
  onMergeClosed: () => void;
}>;
