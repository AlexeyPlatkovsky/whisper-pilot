import { useLayoutEffect, useRef, type ComponentProps } from "react";

/** `field-sizing: content` in the styles does the work where WebKit knows it. */
const GROWS_BY_ITSELF =
  globalThis.CSS?.supports?.("field-sizing", "content") ?? false;

/** A text area as high as its text. */
export function GrowingTextarea(props: ComponentProps<"textarea">) {
  const ref = useRef<HTMLTextAreaElement>(null);
  useLayoutEffect(() => {
    if (GROWS_BY_ITSELF) return;
    const fit = () => {
      const { current: field } = ref;
      if (!field) return;
      field.style.height = "auto";
      const borders = field.offsetHeight - field.clientHeight;
      field.style.height = `${field.scrollHeight + borders}px`;
    };
    fit();
    window.addEventListener("resize", fit);
    return () => window.removeEventListener("resize", fit);
  }, [props.value]);
  return <textarea ref={ref} rows={1} {...props} />;
}
