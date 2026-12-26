import { Activity } from "react";
import { render } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { useOnUnmount } from "./use-on-unmount";

it("runs when the component goes away, and not when its page is hidden", () => {
  const end = vi.fn();
  function Child() {
    useOnUnmount(end);
    return null;
  }
  const page = (mode: "visible" | "hidden", hasChild = true) => <Activity mode={mode}>{hasChild && <Child />}</Activity>;
  const { rerender } = render(page("visible"));
  rerender(page("hidden"));
  rerender(page("visible"));
  expect(end).not.toHaveBeenCalled();
  rerender(page("visible", false));
  expect(end).toHaveBeenCalledOnce();
});
