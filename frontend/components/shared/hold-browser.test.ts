import { afterEach, expect, it } from "vitest";
import { holdBrowser, letBrowserGo, pageHasToGo } from "./hold-browser";

const asks = () => !window.dispatchEvent(new Event("beforeunload", { cancelable: true }));
afterEach(() => document.documentElement.removeAttribute(pageHasToGo));

it("lets the page go whatever guard was there before or comes after", () => {
  const before = holdBrowser();
  expect(asks()).toBe(true);
  letBrowserGo();
  const after = holdBrowser();
  expect(asks()).toBe(false);
  document.documentElement.removeAttribute(pageHasToGo);
  before();
  expect(asks()).toBe(true);
  after();
  expect(asks()).toBe(false);
});
