import { queryOptions, useQuery } from "@tanstack/react-query";
import type { Role } from "@/components/shared/role-labels";
import { keptForReturn } from "@/components/shared/kept-for-return";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { answered } from "../../shared/api/answered";
import { financeKey, type Book } from "../../shared/api/use-books";

type Schemas = components["schemas"];

const membersPerPage = 100;

export const createBook = (body: Schemas["RegisterBookBody"]) => answered(api.POST("/api/finance/books", { body }));

export const saveBook = (opened: Book, body: Omit<Schemas["UpdateBookBody"], "version">) =>
  answered(
    api.PUT("/api/finance/books/{book_id}", {
      params: { path: { book_id: opened.id } },
      body: { ...body, version: opened.version },
    }),
  );

export const removeBook = (book_id: string) =>
  answered(api.DELETE("/api/finance/books/{book_id}", { params: { path: { book_id } } }));

export const startingCategories = (kind: Book["kind"]) =>
  queryOptions({
    queryKey: [...financeKey("starting-categories"), kind],
    ...keptForReturn,
    queryFn: () => answered(api.GET("/api/finance/starting-categories", { params: { query: { kind } } })),
  });

async function readRoles() {
  const roles = new Map<string, Role>();
  for (let page = 1; ; page++) {
    const { data, error, response } = await api.GET("/api/members", {
      params: { query: { page, per_page: membersPerPage } },
    });
    if (!data) throw new ApiError(response, error);
    for (const { id, role } of data.data) roles.set(id, role);
    if (page * membersPerPage >= data.meta.total) return roles;
  }
}

export function useFinanceMembers() {
  return useQuery({
    queryKey: financeKey("members"),
    ...keptForReturn,
    queryFn: async () => {
      const [members, roles] = await Promise.all([answered(api.GET("/api/finance/members")), readRoles()]);
      return members.map((member) => ({ ...member, role: roles.get(member.id) }));
    },
  });
}
