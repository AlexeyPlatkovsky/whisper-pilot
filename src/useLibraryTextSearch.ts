import { useEffect, useState } from "react";
import { searchLibrary, type Library } from "./ipc";

/** Shorter queries are in almost every text. */
const MIN_LENGTH = 3;
const TYPING_PAUSE_MS = 250;
const NOTHING: ReadonlySet<number> = new Set();

/** The ids of the items whose text contains `query`. Empty while it is not known. */
export function useLibraryTextSearch(library: Library, query: string) {
  const [result, setResult] = useState({ query: "", ids: NOTHING });

  useEffect(() => {
    if (query.length < MIN_LENGTH) return;
    let isStale = false;
    const timer = setTimeout(() => {
      searchLibrary(library, query)
        .then((ids) => {
          if (!isStale) setResult({ query, ids: new Set(ids) });
        })
        .catch(() => {
          // The titles are still searched.
        });
    }, TYPING_PAUSE_MS);
    return () => {
      isStale = true;
      clearTimeout(timer);
    };
  }, [library, query]);

  return result.query === query ? result.ids : NOTHING;
}
