import { describe, expect, it } from "vitest";
import { dictionaries } from "@/i18n";

function leafStrings(value: unknown, path = ""): [string, unknown][] {
  if (value && typeof value === "object") {
    return Object.entries(value).flatMap(([key, child]) =>
      leafStrings(child, path ? `${path}.${key}` : key),
    );
  }

  return [[path, value]];
}

describe("translation dictionaries", () => {
  const chinese = leafStrings(dictionaries["zh-Hans"]);
  const english = leafStrings(dictionaries.en);

  it("have exactly the same recursive keys", () => {
    expect(chinese.map(([key]) => key).sort()).toEqual(english.map(([key]) => key).sort());
  });

  it.each([["zh-Hans", chinese], ["en", english]] as const)("%s has no blank translations", (_, entries) => {
    expect(entries.filter(([, value]) => typeof value !== "string" || !value.trim())).toEqual([]);
  });
});
