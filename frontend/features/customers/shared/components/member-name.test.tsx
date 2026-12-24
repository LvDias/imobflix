import { screen } from "@testing-library/react";
import { expect, it } from "vitest";
import { MemberName } from "./member-name";
import { renderSignedIn, serveMembers } from "./test-support";

it("stands inside a paragraph while the names load", async () => {
  serveMembers();
  renderSignedIn(
    <p>
      <MemberName id="membro-caio" /> pediu
    </p>,
    ["customer:read"],
    "agency",
  );
  expect(screen.getByText("Carregando…").closest("p")?.querySelector("div")).toBeNull();
  expect(await screen.findByText(/Caio Teste/)).toBeInTheDocument();
});
