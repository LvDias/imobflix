import { queryOptions } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";
import type { ListingsQuery } from "../api/read-site";
import { previewKey, type Choice, type Draft } from "../templates/api";

export const previewQuery = (choice?: Choice) =>
  queryOptions({
    queryKey: [...previewKey, "site", choice ?? null],
    queryFn: async () => {
      const { data, error, response } = await api.GET("/api/site/preview", { params: { query: choice } });
      if (!data) throw new ApiError(response, error);
      return data.data;
    },
  });

export const draftQuery = (draft: Draft) =>
  queryOptions({
    queryKey: [...previewKey, "draft", draft],
    queryFn: async () => {
      const { data, error, response } = await api.POST("/api/site/preview", { body: draft });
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
