import type { components } from "@/lib/api/schema";

export type Page<Row> = { data: Row[]; meta: components["schemas"]["PageMeta"] };

export const pages = {
  initialPageParam: 1,
  getNextPageParam: ({ meta }: Page<unknown>) => (meta.page * meta.per_page < meta.total ? meta.page + 1 : undefined),
};

export const wholePage = 100;

export async function readWhole<Row>(read: (page: number) => Promise<Page<Row>>) {
  const rows: Row[] = [];
  for (let page = 1; ; page++) {
    const { data, meta } = await read(page);
    rows.push(...data);
    if (page * wholePage >= meta.total) return rows;
  }
}

export function joinPages<Row extends { id: string }>({ pages }: { pages: Page<Row>[] }) {
  const rows = new Map(pages.flatMap(({ data }) => data).map((row) => [row.id, row]));
  return { rows: [...rows.values()], total: pages.at(-1)?.meta.total ?? 0 };
}
