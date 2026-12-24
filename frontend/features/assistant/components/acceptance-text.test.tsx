import { render } from "@testing-library/react";
import { expect, it } from "vitest";
import { AccountText, PersonText } from "./acceptance-text";

// Someone may have accepted these words: a change here means a new version, not a new snapshot.
it.each([
  ["account", AccountText],
  ["person", PersonText],
])("keeps the words of version 1 for the %s", (_name, Text) => {
  const { container } = render(<Text />);
  expect(Array.from(container.querySelectorAll("p, li"), (part) => part.textContent)).toMatchSnapshot();
});
