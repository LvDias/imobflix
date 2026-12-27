import { render, screen } from "@testing-library/react";
import { createElement } from "react";
import { expect, it } from "vitest";
import { ApiError } from "@/lib/api/client";
import { TermsOutdatedError } from "@/lib/api/send";
import { failureText, focusOnMount, isStale, retryAdvice } from "./failure-text";
import { lateText } from "./form-sheet";
import { SaveFailure } from "./save-failure";
import { revealFailure } from "./sensitive-field";

const refused = (status: number, code: string) =>
  new ApiError(new Response(null, { status }), { error: { code, message: "Registro não encontrado.", field: null } });

it("blames the connection only when no answer came", () => {
  expect(failureText(refused(404, "not_found"))).toBe("Não encontramos este registro. Ele pode já ter sido removido ou ter saído da sua lista.");
  expect(failureText(refused(500, "internal"))).toMatch(/O problema é nosso/);
  expect(retryAdvice(refused(503, "internal"))).toMatch(/não da sua conexão/);
  expect(retryAdvice(new TypeError("Failed to fetch"))).toMatch(/conexão/);
  expect(failureText(new TypeError("Failed to fetch"))).toMatch(/Verifique sua conexão/);
});

it("shows the reason of the server when the sending took too long, there are too many or the disk is full", () => {
  for (const error of [refused(408, "body_too_slow"), refused(503, "server_busy"), refused(409, "server_full"), refused(409, "dashboard_limit")]) {
    expect(failureText(error)).toBe("Registro não encontrado.");
  }
});

it("does not ask to read again when the disk is full, in a sheet or after it was closed", () => {
  const full = refused(409, "server_full");
  expect([full, refused(409, "refused"), refused(409, "dashboard_limit"), refused(409, "conflict")].map(isStale)).toEqual([false, false, false, true]);
  expect(lateText(full)).toBe("Registro não encontrado.");
  render(createElement(SaveFailure, { error: full, onReload: async () => {} }));
  expect(screen.getByText("Registro não encontrado.")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Recarregar" })).not.toBeInTheDocument();
});

it("says that nothing was saved because the terms changed, also when the form only read something first", () => {
  for (const error of [refused(403, "terms_outdated"), new TermsOutdatedError("Refused")]) {
    expect(failureText(error)).toBe("Nada foi salvo. Os Termos de uso mudaram. Aceite a versão nova e salve de novo.");
  }
  expect(retryAdvice(new TermsOutdatedError("Refused"))).toMatch(/^Os Termos de uso mudaram\./);
  expect(revealFailure(refused(403, "terms_outdated"))).toMatch(/^Os Termos de uso mudaram\./);
  expect(failureText(refused(403, "forbidden"))).toBe("Você não tem permissão para fazer isso.");
});

it("measures an element that was just inserted before focusing it, so that Safari scrolls to it", () => {
  const node = document.createElement("div");
  const calls: string[] = [];
  node.getBoundingClientRect = () => {
    calls.push("measure");
    return new DOMRect();
  };
  node.focus = () => calls.push("focus");
  focusOnMount(node);
  expect(calls).toEqual(["measure", "focus"]);
});
