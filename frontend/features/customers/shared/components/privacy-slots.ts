import type { SheetControl } from "./use-sheet";

export type Person = { id: string; name: string };

export type MergeSheetType = React.ComponentType<{
  contact: Person;
  other?: Person;
  sheet: SheetControl["sheet"];
}>;

export type PrivacyActionsType = React.ComponentType<{
  contact: Person;
  mergeWith: (Person & { opener?: HTMLElement }) | undefined;
  onMergeClosed: () => void;
}>;
