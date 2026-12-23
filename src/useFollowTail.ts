import { useCallback, useLayoutEffect, useRef, type UIEvent } from "react";

const NEAR_END_PX = 48;

/** Keeps the growing transcript of `id` scrolled to its end until the user
 * scrolls up. Coming back near the end, or another `id`, resumes it. */
export function useFollowTail(
  id: number | null,
  isGrowing: boolean,
  content: unknown[],
) {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const isFollowing = useRef(true);

  useLayoutEffect(() => {
    isFollowing.current = true;
  }, [id]);
  useLayoutEffect(() => {
    const container = containerRef.current;
    if (isGrowing && isFollowing.current && container)
      container.scrollTop = container.scrollHeight;
    // The caller says what the transcript is made of.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [isGrowing, ...content]);

  const onScroll = useCallback((event: UIEvent<HTMLDivElement>) => {
    const { scrollHeight, clientHeight, scrollTop } = event.currentTarget;
    isFollowing.current =
      scrollHeight - clientHeight - scrollTop <= NEAR_END_PX;
  }, []);

  return { containerRef, onScroll };
}
