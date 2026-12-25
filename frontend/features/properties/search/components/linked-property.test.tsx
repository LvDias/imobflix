import { screen } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { expect, it } from "vitest";
import { server } from "@/test/server";
import { broker, flat, flatOverview, renderSignedIn } from "../../shared/test-support";
import { LinkedProperty } from "./linked-property";

const at = `*/api/properties/${flat.id}`;

it.each(["individual", "agency"] as const)("asks for what the person may read in an account: %s", async (kind) => {
  const asked: string[] = [];
  server.use(
    http.get(at, () => {
      asked.push("individual");
      return HttpResponse.json({ data: flat });
    }),
    http.get(`${at}/overview`, () => {
      asked.push("agency");
      return HttpResponse.json({ data: flatOverview });
    }),
  );
  renderSignedIn(<LinkedProperty id={flat.id} code={flat.code} />, broker, true, false, kind);
  expect(await screen.findByRole("link", { name: flat.title })).toHaveAttribute("href", `/imoveis/${flat.id}`);
  expect(asked).toEqual([kind]);
});
