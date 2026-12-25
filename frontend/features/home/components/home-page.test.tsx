import { screen, waitFor } from "@testing-library/react";
import { expect, it } from "vitest";
import { NoticeWait } from "@/components/shared/home-block";
import { renderSignedIn } from "@/features/customers/shared/components/test-support";
import { HomePage } from "./home-page";

const loading = { isLoading: true, failureCount: 0 };

it.each([
  ["the first answer", loading, true],
  ["a new try after a failure", { ...loading, failureCount: 1 }, false],
  ["nothing, once it answered", { ...loading, isLoading: false }, false],
])("marks the place of a notice for %s", async (_, query, waits) => {
  const entries = [
    { id: "today", permission: "customer:read", block: <p>Hoje</p> },
    { id: "late", permission: "customer:read", block: <NoticeWait query={query} /> },
    { id: "deals", permission: "customer:read", block: <p>Negócios</p> },
  ];
  const { container } = renderSignedIn(<HomePage entries={entries} start={null} />, ["customer:read"]);
  await waitFor(() => expect(screen.getByText("Negócios")).toBeInTheDocument());
  expect(container.querySelectorAll("[data-loading][hidden]")).toHaveLength(waits ? 1 : 0);
});
