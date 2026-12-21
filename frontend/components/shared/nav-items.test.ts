import { describe, expect, it } from "vitest";
import { isActive } from "./nav-items";

describe("isActive", () => {
  it("matches the route and its children, root only itself", () => {
    expect(isActive("/", "/")).toBe(true);
    expect(isActive("/clientes", "/")).toBe(false);
    expect(isActive("/configuracoes/auditoria", "/configuracoes")).toBe(true);
    expect(isActive("/configuracoesx", "/configuracoes")).toBe(false);
  });
});
