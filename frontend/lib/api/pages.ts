import type { components } from "@/lib/api/schema";

export type Page<Row> = { data: Row[]; meta: components["schemas"]["PageMeta"] };

export const pages = {
  initialPageParam: 1,
  getNextPageParam: ({ meta }: Page<unknown>) => (meta.page * meta.per_page < meta.total ? meta.page + 1 : undefined),
};

export function joinPages<Row extends { id: string }>({ pages }: { pages: Page<Row>[] }) {
  const rows = new Map(pages.flatMap(({ data }) => data).map((row) => [row.id, row]));
  return { rows: [...rows.values()], total: pages.at(-1)?.meta.total ?? 0 };
}
