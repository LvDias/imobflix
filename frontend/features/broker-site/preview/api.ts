import { queryOptions } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";
import type { ListingsQuery } from "../api/read-site";
import { previewKey, type ReadyLook } from "../templates/api";

export const previewQuery = (ready?: ReadyLook) =>
  queryOptions({
    queryKey: [...previewKey, "site", ready ?? null],
    queryFn: async () => {
      const { data, error, response } = await api.GET("/api/site/preview", { params: { query: { ready } } });
      if (!data) throw new ApiError(response, error);
      return data.data;
    },
  });

export const previewListingsQuery = (query: ListingsQuery) =>
  queryOptions({
    queryKey: [...previewKey, "listings", query],
    queryFn: async () => {
      const { data, error, response } = await api.GET("/api/site/preview/listings", { params: { query } });
      if (!data) throw new ApiError(response, error);
      return data;
    },
  });

// Null: it is not on the site.
export const previewListingQuery = (code?: string) =>
  queryOptions({
    queryKey: [...previewKey, "listing", code ?? null],
    queryFn: async () => {
      if (!code) return null;
      const { data, error, response } = await api.GET("/api/site/preview/listings/{code}", { params: { path: { code } } });
      if (response.status === 404) return null;
      if (!data) throw new ApiError(response, error);
      return data.data;
    },
  });
