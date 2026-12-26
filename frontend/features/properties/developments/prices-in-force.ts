import type { Development } from "./api/use-developments";

// The API says which list is in force. The page may stay open while it ends, or while the next one starts: the day only takes
// the prices away, and never chooses others.
export const hasPricesInForce = (
  { next_price_list: next, price_list: list }: Pick<Development, "next_price_list" | "price_list">,
  day: string,
) => list?.state === "in_force" && !(list.ends_on && list.ends_on < day) && !(next && next.starts_on <= day);
