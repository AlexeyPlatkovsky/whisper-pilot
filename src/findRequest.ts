const requests = new EventTarget();

/** Asks the open transcript to show where `query` occurs. */
export function requestFind(query: string) {
  requests.dispatchEvent(new CustomEvent("find", { detail: query }));
}

export function onFindRequest(handler: (query: string) => void) {
  const listener = (event: Event) =>
    handler((event as CustomEvent<string>).detail);
  requests.addEventListener("find", listener);
  return () => requests.removeEventListener("find", listener);
}
