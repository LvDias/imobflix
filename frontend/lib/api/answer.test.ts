import { http, HttpResponse } from "msw";
import { expect, it } from "vitest";
import { server } from "@/test/server";
import { answer } from "./answer";
import { api } from "./client";

it("is refused by the types for a route that answers with no body, whose success it would read as an error", async () => {
  server.use(http.delete("*/api/dashboards/painel", () => new HttpResponse(null, { status: 204 })));
  const request = api.DELETE("/api/dashboards/{id}", { params: { path: { id: "painel" } } });
  // @ts-expect-error -- this is the check: without the error, tsc fails here.
  await expect(answer(request)).rejects.toMatchObject({ status: 204 });
});
