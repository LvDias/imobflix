import { QueryClientProvider } from "@tanstack/react-query";
import { render, waitFor } from "@testing-library/react";
import { http } from "msw";
import { expect, it } from "vitest";
import { createQueryClient } from "@/components/shared/providers";
import { server } from "@/test/server";
import { flat, refuse } from "../../shared/test-support";
import { PhotoStrip } from "./photo-strip";

it("keeps no place for a list that failed, even while it is asked for again", async () => {
  server.use(http.get(`*/api/properties/${flat.id}/photos`, () => refuse(500)));
  const { container } = render(
    <QueryClientProvider client={createQueryClient()}>
      <PhotoStrip propertyId={flat.id} canEdit />
    </QueryClientProvider>,
  );
  expect(container.querySelector("div.bg-muted")).toBeInTheDocument();
  await waitFor(() => expect(container).toBeEmptyDOMElement(), { timeout: 700 });
});
