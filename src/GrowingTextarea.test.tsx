import { render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { GrowingTextarea } from "./GrowingTextarea";

afterEach(() => vi.restoreAllMocks());

/** jsdom has no `field-sizing`, like the WebKit of macOS 13. */
it("follows its text where the styles cannot do it", () => {
  const height = vi
    .spyOn(HTMLElement.prototype, "scrollHeight", "get")
    .mockReturnValue(40);
  const field = (text: string) => (
    <GrowingTextarea aria-label="Summary" value={text} onChange={vi.fn()} />
  );
  const { rerender } = render(field("One line"));
  expect(screen.getByRole("textbox")).toHaveStyle({ height: "40px" });

  height.mockReturnValue(120);
  rerender(field("One line\nand more of them"));

  expect(screen.getByRole("textbox")).toHaveStyle({ height: "120px" });
});
