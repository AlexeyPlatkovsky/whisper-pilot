import { expect, it } from "vitest";
import { findText } from "./findText";

function found(html: string, query: string) {
  const root = document.createElement("div");
  root.innerHTML = html;
  return findText(root, query).map(String);
}

it("finds every occurrence in any case", () => {
  expect(found("<p>Budget, budget</p><p>BUDGET</p>", "budget")).toEqual([
    "Budget",
    "budget",
    "BUDGET",
  ]);
  expect(found("<p>Ещё раз, еще раз</p>", "еще")).toEqual(["Ещё", "еще"]);
});

it("finds a phrase that runs over several elements", () => {
  expect(
    found("<p><span>the final</span> <span>roadmap</span></p>", "final road"),
  ).toEqual(["final road"]);
  expect(found("<p>once</p><p>again</p>", "once again")).toHaveLength(1);
  expect(found("<p>once</p><p>again</p>", "onceagain")).toHaveLength(0);
});

it("takes special characters literally", () => {
  expect(found("<p>100% (a+b) [x]</p>", "(a+b) [")).toEqual(["(a+b) ["]);
  expect(found("<p>abc</p>", "a.c")).toEqual([]);
  expect(found("<p>abc</p>", "  ")).toEqual([]);
});

it("skips what is not part of the text", () => {
  expect(
    found(
      '<div><div class="wp-speaker-head">Anna 00:05</div><p>for Anna</p></div>',
      "anna",
    ),
  ).toEqual(["Anna"]);
});
