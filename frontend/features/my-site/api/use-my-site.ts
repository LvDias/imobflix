import { notifyManager, useInfiniteQuery, useQuery, useQueryClient } from "@tanstack/react-query";
import { readAgain } from "@/components/shared/read-again";
import { answer } from "@/lib/api/answer";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { useCurrentUser } from "@/lib/session";

type Schemas = components["schemas"];
export type MySite = Schemas["MySiteDto"];
export type SiteForm = Schemas["SiteFormSettingsDto"];
export type Listing = Schemas["MySiteListingRowDto"];
export type ListingDraft = Schemas["MySiteListingDto"];
export type ListingChange = Omit<Schemas["SaveMySiteListingBody"], "version">;

// Everything of the own site starts with this key, also what the look and the preview read.
export const siteKey = ["my-site"];
const settingsKey = [...siteKey, "settings"];
const formKey = [...siteKey, "form"];
const listingsKey = [...siteKey, "listings"];
const highlightsKey = [...listingsKey, "highlights"];

export const maxHighlights = 6;
export const maxListings = 200;
// The addresses of the photos last 10 minutes.
export const photosLast = 8 * 60_000;

export function useSiteAccess() {
  const { data: user } = useCurrentUser();
  return Boolean(user?.site_enabled && user.workspace?.permissions.includes("workspace:write"));
}

export const useMySite = (enabled = true) =>
  useQuery({
    queryKey: settingsKey,
    queryFn: ({ signal }) => answer(api.GET("/api/site", { signal })),
    enabled,
  });

export const useSiteForm = () =>
  useQuery({ queryKey: formKey, queryFn: ({ signal }) => answer(api.GET("/api/site/form", { signal })) });

// Only what the site shows of it, and how the check of the CRECI is: the rest is private, and stays out of this cache.
export const useBroker = () =>
  useQuery({
    queryKey: [...siteKey, "profile"],
    queryFn: async ({ signal }) => {
      const profile = await answer(api.GET("/api/profile", { signal }));
      return { ...profile.public, check_state: profile.creci_check?.state };
    },
  });

type ListingFilters = { is_chosen?: boolean; only_ready?: boolean; has_hold?: boolean; search?: string };

async function readListings(query: ListingFilters & { page: number; per_page: number }, signal?: AbortSignal) {
  const { data, error, response } = await api.GET("/api/site/listings", { params: { query }, signal });
  if (!data) throw new ApiError(response, error);
  return data;
}

export const useListings = (filters: ListingFilters) =>
  useInfiniteQuery({
    queryKey: [...listingsKey, "list", filters],
    queryFn: ({ pageParam, signal }) => readListings({ ...filters, page: pageParam, per_page: 20 }, signal),
    initialPageParam: 1,
    getNextPageParam: ({ meta }) => (meta.page * meta.per_page < meta.total ? meta.page + 1 : undefined),
    refetchInterval: photosLast,
  });

// A new order names all of them, and they may be in any page of the list.
type Highlight = Pick<Listing, "code" | "property_id" | "title">;

async function readHighlights(signal?: AbortSignal) {
  const rows: Listing[] = [];
  for (let page = 1; ; page++) {
    const { data, meta } = await readListings({ is_chosen: true, page, per_page: 100 }, signal);
    rows.push(...data);
    if (page * meta.per_page >= meta.total) break;
  }
  return rows
    .flatMap(({ code, highlight_position, property_id, title }) =>
      typeof highlight_position === "number" ? { code, highlight_position, property_id, title } : [],
    )
    .toSorted((a, b) => a.highlight_position - b.highlight_position);
}

export const useHighlights = (enabled: boolean) =>
  useQuery({ queryKey: highlightsKey, queryFn: ({ signal }) => readHighlights(signal), enabled });

export const useHeldListings = (enabled: boolean) =>
  useQuery({
    queryKey: [...listingsKey, "held"],
    queryFn: ({ signal }) => readListings({ has_hold: true, page: 1, per_page: 5 }, signal),
    enabled,
  });

// The list, and not the draft, whose reading is written in the audit.
export const useListingOf = ({ code, id }: { code: string; id: string }, enabled: boolean) =>
  useQuery({
    queryKey: [...listingsKey, "of", id],
    queryFn: async ({ signal }) => {
      const { data } = await readListings({ is_chosen: true, search: code, page: 1, per_page: 20 }, signal);
      return data.find(({ property_id }) => property_id === id) ?? null;
    },
    enabled,
  });

const readDraft = (id: string, signal?: AbortSignal) =>
  answer(api.GET("/api/site/listings/{property_id}", { params: { path: { property_id: id } }, signal }));

// Each reading is written in the audit, so it is read when the sheet opens, and again only for the addresses of the photos.
export const useListingDraft = (id: string) =>
  useQuery({
    queryKey: [...siteKey, "draft", id],
    queryFn: ({ signal }) => readDraft(id, signal),
    staleTime: Infinity,
    gcTime: 0,
    refetchInterval: photosLast,
    // The interval stops in a tab left behind, and the addresses do not wait for it.
    refetchOnWindowFocus: ({ state }) => (Date.now() - state.dataUpdatedAt > photosLast ? "always" : false),
  });

// As the draft, never one of before: the check would say that an older price or district was read.
export const useListedProperty = (id: string) =>
  useQuery({
    queryKey: [...siteKey, "property", id],
    queryFn: ({ signal }) => answer(api.GET("/api/properties/{id}", { params: { path: { id } }, signal })),
    gcTime: 0,
  });

export const checkAddress = async (address: string) =>
  (await answer(api.GET("/api/site/address-availability", { params: { query: { address } } }))).is_available;

export function useSiteWrites() {
  const client = useQueryClient();

  // Also after a refusal or a lost answer: what is on the screen has to say how the site is now.
  async function thenRead<Saved>(key: string[] | undefined, request: Promise<Saved>) {
    try {
      const saved = await request;
      await client.cancelQueries({ queryKey: siteKey });
      if (key) {
        client.setQueryData(key, saved);
        // The screen hears of it in a timer: the form of the next step would open with the version before.
        await new Promise<void>((resolve) => notifyManager.schedule(resolve));
      }
      return saved;
    } finally {
      void client.invalidateQueries({ queryKey: siteKey, predicate: ({ queryKey }) => queryKey[1] !== "draft" });
    }
  }

  // The property says in its record whether it is on the site.
  async function listing<Saved>(request: Promise<Saved>) {
    try {
      return await thenRead(undefined, request);
    } finally {
      void client.invalidateQueries({ queryKey: ["properties"] });
    }
  }

  const saveListing = (id: string, version: number, change: ListingChange) =>
    listing(
      answer(
        api.PUT("/api/site/listings/{property_id}", {
          params: { path: { property_id: id } },
          body: { ...change, version },
        }),
      ),
    );

  // In the new order at once: the row that moves takes the focus with it. A new one comes with the next reading.
  const highlight = (property_ids: string[]) =>
    thenRead(
      highlightsKey,
      api.PUT("/api/site/highlights", { body: { property_ids } }).then(({ error, response }) => {
        if (!response.ok) throw new ApiError(response, error);
        const rows = client.getQueryData<Highlight[]>(highlightsKey);
        return rows && property_ids.flatMap((id) => rows.filter(({ property_id }) => property_id === id));
      }),
    );

  return {
    update: (body: Schemas["UpdateSiteBody"]) => thenRead(settingsKey, answer(api.PUT("/api/site", { body }))),
    changeAddress: (body: Schemas["ChangeSiteAddressBody"]) =>
      thenRead(settingsKey, answer(api.PUT("/api/site/address", { body }))),
    usePortrait: (body: Schemas["SetSitePortraitBody"]) =>
      thenRead(settingsKey, answer(api.PUT("/api/site/portrait", { body }))),
    turn: (body: Schemas["SetSiteStateBody"]) => thenRead(settingsKey, answer(api.PUT("/api/site/state", { body }))),
    updateForm: (body: Schemas["UpdateSiteFormBody"]) => thenRead(formKey, answer(api.PUT("/api/site/form", { body }))),
    saveListing,
    takeOff: ({ property_id, version }: Listing) =>
      listing(
        answer(api.DELETE("/api/site/listings/{property_id}", { params: { path: { property_id }, query: { version } } })),
      ),
    // With the texts and the photos that were checked before it was taken off. False, and nothing sent, when they changed
    // since the answer of taking it off: nobody here read what would be published.
    async putBack({ property_id: id, version }: Listing) {
      const { has_changed_text, photos, site_description, site_title, source_hash, version: current } = await readDraft(id);
      if (current !== version || has_changed_text) return false;
      await saveListing(id, version, {
        source_hash,
        title: site_title ?? null,
        description: site_description ?? null,
        photos: photos.filter(({ is_chosen }) => is_chosen).map(({ caption, photo_id }) => ({ caption, photo_id })),
        is_checked: true,
        accepts_findings: true,
        keeps_new_photos: true,
      });
      return true;
    },
    highlight,
    // In the place where it was, among the ones of now. False when there is no more room.
    async highlightAgain(id: string, position: number) {
      const ids = (await readHighlights()).map(({ property_id }) => property_id);
      if (ids.includes(id)) return true;
      if (ids.length >= maxHighlights) return false;
      await highlight(ids.toSpliced(position - 1, 0, id));
      return true;
    },
    reload: () => Promise.all([readAgain(client, settingsKey), readAgain(client, formKey)]),
    reloadDraft: (id: string) => readAgain<ListingDraft>(client, [...siteKey, "draft", id]),
  };
}
