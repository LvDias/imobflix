import { screen, waitFor } from "@testing-library/react";
import { http } from "msw";
import { beforeEach, expect, it } from "vitest";
import { server } from "@/test/server";
import { broker, list, renderSignedIn } from "../../shared/test-support";
import { FirstStepsProperties } from "./first-steps-properties";

let asked: string[];
let properties: unknown[];
let developments: unknown[];

beforeEach(() => {
  asked = [];
  properties = [];
  developments = [];
  server.use(
    http.get("*/api/properties", ({ request }) => {
      asked.push(`properties ${new URL(request.url).searchParams.get("status")}`);
      return list(properties);
    }),
    http.get("*/api/developments", () => {
      asked.push("developments");
      return list(developments);
    }),
  );
});

const property = ["Cadastrar imóvel", "/imoveis?novo=1"];
const development = ["Cadastrar empreendimento", "/imoveis/empreendimentos?novo=1"];

it.each([
  ["both", true, [property, development], ["properties all", "developments"]],
  ["only the property with the developments turned off", false, [property], ["properties all"]],
])("offers %s", async (_, enabled, links, reads) => {
  renderSignedIn(<FirstStepsProperties />, broker, true, enabled);
  await screen.findByRole("link", { name: "Cadastrar imóvel" });
  expect(screen.getAllByRole("link").map((link) => [link.textContent, link.getAttribute("href")])).toEqual(links);
  expect(asked).toEqual(reads);
});

it.each<[string, () => void, string[], boolean, string[]]>([
  ["there is a property, even off the market", () => (properties = [{}]), broker, true, ["properties all"]],
  ["there is a development", () => (developments = [{}]), broker, true, ["properties all", "developments"]],
  ["nobody can register", () => {}, ["property:read"], true, []],
  ["the properties are turned off", () => {}, broker, false, []],
])("says nothing when %s", async (_, prepare, permissions, enabled, reads) => {
  prepare();
  const { client, container } = renderSignedIn(<FirstStepsProperties />, permissions, enabled, enabled);
  await waitFor(() => {
    expect(asked).toEqual(reads);
    expect(client.isFetching()).toBe(0);
  });
  await waitFor(() => expect(container).toBeEmptyDOMElement());
});
