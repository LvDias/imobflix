import {
  onlineManager,
  QueryClient,
  QueryClientProvider,
  QueryObserver,
  type QueryKey,
} from "@tanstack/react-query";
import { act, renderHook } from "@testing-library/react";
import { afterEach, expect, it } from "vitest";
import { useContactWrites } from "@/features/customers/contacts/api/use-contacts";
import { useDealWrites } from "@/features/customers/deal/api/use-deal";
import { useCaptorChange } from "@/features/customers/properties/api/use-property";
import { useLabelWrites } from "@/features/customers/settings/api/use-label-writes";
import { useLeadFormWrites } from "@/features/customers/settings/api/use-lead-forms";
import { useDevelopmentWrites } from "@/features/properties/developments/api/use-developments";
import { propertyAlbum } from "@/features/properties/record/api/photo-album";
import { usePhotoWrites } from "@/features/properties/record/api/use-photos";
import { usePropertyWrites } from "@/features/properties/shared/api/use-properties";

afterEach(() => act(() => onlineManager.setOnline(true)));

type Reading = {
  queryKey: QueryKey;
  data: unknown;
  useReload: () => () => Promise<unknown>;
};

const record = { id: "1", version: 1 };
const readings: [string, Reading][] = [
  [
    "deal",
    {
      queryKey: ["customers", "deal", "1"],
      data: record,
      useReload: () => useDealWrites("1").reload,
    },
  ],
  [
    "customer",
    {
      queryKey: ["customers", "contact", "1"],
      data: record,
      useReload: () => {
        const { reload } = useContactWrites();
        return () => reload("1");
      },
    },
  ],
  [
    "property",
    {
      queryKey: ["properties", "record", "1"],
      data: record,
      useReload: () => {
        const { reload } = usePropertyWrites();
        return () => reload("1");
      },
    },
  ],
  [
    "captor",
    {
      queryKey: ["properties", "record", "1"],
      data: record,
      useReload: () => useCaptorChange("1").readAgain,
    },
  ],
  [
    "development",
    {
      queryKey: ["properties", "developments", "record", "1"],
      data: record,
      useReload: () => {
        const { reload } = useDevelopmentWrites();
        return () => reload("1");
      },
    },
  ],
  [
    "photos",
    {
      queryKey: ["properties", "record", "1", "photos"],
      data: { data: [], meta: {} },
      useReload: () => usePhotoWrites(propertyAlbum("1")).readAgain,
    },
  ],
  [
    "lead form",
    {
      queryKey: ["customers", "lead-forms"],
      data: {
        pages: [{ data: [record], meta: { page: 1, per_page: 20, total: 1 } }],
        pageParams: [1],
      },
      useReload: () => {
        const { reload } = useLeadFormWrites();
        return () => reload("1");
      },
    },
  ],
  [
    "label",
    {
      queryKey: ["customers", "labels"],
      data: [record],
      useReload: () => {
        const { reload } = useLabelWrites();
        return () => reload("1");
      },
    },
  ],
];

it.each(readings)(
  "does not give what was there before as if it were read now, without network (%s)",
  async (_, { queryKey, data, useReload }) => {
    const client = new QueryClient();
    client.setQueryData(queryKey, data);
    const stop = new QueryObserver(client, {
      queryKey,
      queryFn: async () => data,
      staleTime: Infinity,
    }).subscribe(() => {});
    const { result } = renderHook(useReload, {
      wrapper: ({ children }) => (
        <QueryClientProvider client={client}>{children}</QueryClientProvider>
      ),
    });
    await act(async () => {
      await expect(result.current()).resolves.toBeDefined();
    });
    act(() => onlineManager.setOnline(false));
    await expect(result.current()).rejects.toThrow();
    stop();
  },
);
