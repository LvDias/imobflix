import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { renderHook } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { usePropertyOwners, useRegistryNumber } from "@/features/customers/properties/api/use-property";
import { useAuthorizations, useAuthorizationSituation } from "@/features/customers/properties/api/use-authorizations";
import { usePropertyFiles } from "@/features/customers/properties/api/use-property-files";
import { useCommissions } from "@/features/finance/commissions/api/commissions";
import { useTransfer } from "@/features/finance/entries/api/transfers";
import { useBooks } from "@/features/finance/shared/api/use-books";
import { useSummary } from "@/features/finance/reports/api/use-reports";
import { usePhotos } from "@/features/properties/record/api/use-photos";
import { useProperty } from "@/features/properties/shared/api/use-properties";
import { useInvitations, useMembers } from "@/features/workspace/api/use-people";
import { keptForReturn } from "./kept-for-return";

const property = { id: "imovel", version: 1 };
const minute = 60_000;
const hour = keptForReturn.gcTime;

// The list is closed: another reading that waits an hour needs a decision about whose data it holds.
test.each<{ name: string; use: () => unknown; time: number }>([
  { name: "books", use: () => useBooks(), time: hour },
  { name: "a property", use: () => useProperty("imovel"), time: hour },
  { name: "owners", use: () => usePropertyOwners(property), time: hour },
  { name: "members", use: () => useMembers(1), time: hour },
  { name: "invitations", use: () => useInvitations(1), time: 5 * minute },
  { name: "registry number", use: () => useRegistryNumber(property), time: 5 * minute },
  { name: "authorizations", use: () => useAuthorizations("imovel"), time: 5 * minute },
  { name: "the situation of the authorizations", use: () => useAuthorizationSituation(property), time: 5 * minute },
  { name: "files", use: () => usePropertyFiles("imovel"), time: 5 * minute },
  { name: "photos", use: () => usePhotos("imovel"), time: 5 * minute },
  { name: "commissions", use: () => useCommissions("to_review", 1), time: 5 * minute },
  { name: "a report", use: () => useSummary("pessoal", 2026, 12), time: 5 * minute },
  { name: "a transfer", use: () => useTransfer("transferencia"), time: 0 },
])("$name: how long the reading waits for its page", ({ use, time }) => {
  vi.stubGlobal("fetch", () => new Promise(() => {}));
  const client = new QueryClient();
  renderHook(use, { wrapper: ({ children }) => <QueryClientProvider client={client}>{children}</QueryClientProvider> });
  const [query] = client.getQueryCache().getAll();
  expect(query.options.gcTime ?? 5 * minute).toBe(time);
  vi.unstubAllGlobals();
});
