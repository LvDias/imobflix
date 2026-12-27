import { describe, expect, it } from "vitest";
import type { components } from "@/lib/api/schema";
import { canOpen, isActive, phoneItems } from "./nav-items";

describe("isActive", () => {
  it("matches the route and its children, root only itself", () => {
    expect(isActive("/", "/")).toBe(true);
    expect(isActive("/clientes", "/")).toBe(false);
    expect(isActive("/configuracoes/auditoria", "/configuracoes")).toBe(true);
    expect(isActive("/configuracoesx", "/configuracoes")).toBe(false);
  });
});

describe("Meu site", () => {
  const as = (site_enabled: boolean | undefined, ...permissions: string[]) =>
    ({ site_enabled, workspace: { permissions } }) as unknown as components["schemas"]["CurrentUserDto"];
  const sees = (user: ReturnType<typeof as>) => phoneItems((item) => canOpen(item, user)).more.some(({ href }) => href === "/meu-site");

  it("needs the switch and the permission, and on the phone is always in Mais", () => {
    expect(sees(as(true, "workspace:write"))).toBe(true);
    expect(sees(as(undefined, "workspace:write"))).toBe(false);
    expect(sees(as(true, "property:read", "customer:read"))).toBe(false);
  });
});
