import { expect, it } from "vitest";
import { returnPath, signInPath } from "./session";

it.each([
  ["", "/"],
  ["?voltar=/clientes", "/clientes"],
  ["?voltar=%2Fconfiguracoes%2Fauditoria%3Fpagina%3D2", "/configuracoes/auditoria?pagina=2"],
  ["?voltar=clientes", "/"],
  ["?voltar=https://evil.example", "/"],
  ["?voltar=//evil.example", "/"],
  ["?voltar=/%5Cevil.example", "/"],
  ["?voltar=/%09/evil.example", "/"],
  ["?voltar=/%0A/evil.example", "/"],
  ["?voltar=/%0D/evil.example", "/"],
  ["?voltar=%20//evil.example", "/"],
  ["?voltar=javascript:alert(1)", "/"],
])("returnPath(%s) is %s and stays on this site", (search, path) => {
  expect(returnPath(search)).toBe(path);
  expect(new URL(returnPath(search), "https://app.example").origin).toBe("https://app.example");
});

it("signInPath keeps the page the person wanted", () => {
  expect(signInPath({})).toBe("/entrar");
  const path = signInPath({ notice: "sessao-encerrada", returnTo: "/configuracoes/auditoria?pagina=2" });
  expect(path).toMatch(/^\/entrar\?aviso=sessao-encerrada&/);
  expect(returnPath(path.slice(path.indexOf("?")))).toBe("/configuracoes/auditoria?pagina=2");
});
