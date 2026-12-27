import { expect, it } from "vitest";
import { findSite, siteBase } from "./base";

it.each([
  ["/corretor/ana-exemplo", { address: "ana-exemplo", path: "" }],
  ["/corretor/ana-exemplo/imoveis", { address: "ana-exemplo", path: "/imoveis" }],
  ["/corretor/ana-exemplo/imoveis/casa-im-0042", { address: "ana-exemplo", path: "/imoveis/casa-im-0042" }],
  ["/corretor", undefined],
  ["/corretor/", undefined],
  ["/corretores/ana-exemplo", undefined],
  ["/imoveis/corretor/ana-exemplo", undefined],
  ["/", undefined],
])("finds the site of %s", (pathname, site) => {
  expect(findSite({ pathname })).toEqual(site);
});

it("writes the address that it finds", () => {
  expect(findSite({ pathname: `${siteBase("ana-exemplo")}/sobre` })).toEqual({ address: "ana-exemplo", path: "/sobre" });
});
