import { cache } from "react";
import { headers } from "next/headers";
import { notFound } from "next/navigation";
import createClient from "openapi-fetch";
import type { paths } from "@/lib/api/schema";
import type { Purpose } from "../types";

// "busy": too many pages from this visitor. "down": the API did not answer.
export type Problem = "busy" | "down";
type Reading<Data> = { data: Data; problem?: undefined } | { data?: undefined; problem: Problem };

// The visitor is never signed in here: no cookie goes, and only the address that Caddy wrote is repeated.
const publicApi = cache(async () => {
  const forwarded = (await headers()).get("x-forwarded-for");
  // Without the address of the API in this server, no site exists.
  const baseUrl = process.env.API_INTERNAL_URL;
  if (!baseUrl) notFound();
  return createClient<paths>({
    baseUrl,
    cache: "no-store",
    headers: forwarded ? { "X-Forwarded-For": forwarded } : {},
  });
});

type Answer<Data> = { data?: Data; response: Response };

// Undefined: 404.
async function read<Data>(ask: (signal: AbortSignal) => Promise<Answer<Data>>): Promise<Reading<Data> | undefined> {
  try {
    const { data, response } = await ask(AbortSignal.timeout(10_000));
    if (data !== undefined) return { data };
    if (response.status === 404) return undefined;
    return { problem: response.status === 429 ? "busy" : "down" };
  } catch {
    return { problem: "down" };
  }
}

// What the API wraps in `data`.
const inside = <Data>(reading: Reading<{ data: Data }>): Reading<Data> =>
  reading.data ? { data: reading.data.data } : { problem: reading.problem };

// Undefined: no site is open there.
export const findOpenSite = cache(async (address: string) => {
  if (!process.env.API_INTERNAL_URL) return undefined;
  const api = await publicApi();
  const site = await read((signal) => api.GET("/api/public/sites/{address}", { params: { path: { address } }, signal }));
  return site && inside(site);
});

export const readSite = async (address: string) => (await findOpenSite(address)) ?? notFound();

export type ListingsQuery = NonNullable<
  paths["/api/public/sites/{address}/listings"]["get"]["parameters"]["query"]
> & { purpose?: Purpose };

const readListingsOnce = cache(async (address: string, asked: string) => {
  const api = await publicApi();
  const query = JSON.parse(asked) as ListingsQuery;
  const page = await read((signal) =>
    api.GET("/api/public/sites/{address}/listings", { params: { path: { address }, query }, signal }),
  );
  return page ?? notFound();
});

// The title and the page ask the same: as text, both are one request.
export const readListings = (address: string, query: ListingsQuery) => readListingsOnce(address, JSON.stringify(query));

export const readListing = cache(async (address: string, slug: string) => {
  // Only the code at the end finds the property.
  const code = /[a-z]{2}-\d+$/i.exec(slug)?.[0].toUpperCase();
  if (!code) return undefined;
  const api = await publicApi();
  const listing = await read((signal) =>
    api.GET("/api/public/sites/{address}/listings/{code}", { params: { path: { address, code } }, signal }),
  );
  return listing && inside(listing);
});
