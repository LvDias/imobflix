import { useLostSheets } from "@/components/shared/use-lost-sheets";
import { booksKey } from "../api/use-books";

// `page`: the book, both books of a page of two, or the list of the books.
export const useLostText = (page: string | undefined, isShown: boolean) =>
  useLostSheets(page, isShown, ([feature, scope]) =>
    feature === "finance" && (scope === booksKey[1] || (page?.split(" ").includes(String(scope)) ?? false)),
  );
