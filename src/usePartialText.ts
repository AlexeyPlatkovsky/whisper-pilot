import { useCallback, useRef, useState } from "react";
import { stabilizePartial, type StablePartial } from "./partialStability";

const NOTHING: StablePartial = { stable: "", unstable: "" };

/** Speech that is still being recognized. Each text replaces the previous one,
 * and the words that both have are shown as settled. */
export function usePartialText() {
  const [partial, setPartial] = useState(NOTHING);
  const previous = useRef("");
  const showPartial = useCallback((text: string) => {
    setPartial(stabilizePartial(previous.current, text));
    previous.current = text;
  }, []);
  const clearPartial = useCallback(() => {
    previous.current = "";
    setPartial(NOTHING);
  }, []);
  return { partial, showPartial, clearPartial };
}
