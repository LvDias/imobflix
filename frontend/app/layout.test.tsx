import { renderToStaticMarkup } from "react-dom/server";
import { expect, it, vi } from "vitest";
import RootLayout from "./layout";

vi.mock("next/font/google", () => ({ Geist: () => ({ variable: "geist" }) }));
vi.mock("next/server", () => ({ connection: () => Promise.resolve() }));

it("leaves the session and the theme to the layout of each group", async () => {
  const page = renderToStaticMarkup(await RootLayout({ children: "Página" }));
  expect(page).toContain("<body>Página</body>");
});
