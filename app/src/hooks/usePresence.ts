import { useEffect, useState } from 'react';

/**
 * Keep a closing element mounted long enough for its exit animation.
 *
 * Returns `mounted` (render while true) and `closing` (add the exit class).
 * With `prefers-reduced-motion: reduce` the exit is instant.
 */
export function usePresence(
  open: boolean,
  duration = 160,
): { mounted: boolean; closing: boolean } {
  const reduced =
    typeof window !== 'undefined' && typeof window.matchMedia === 'function'
      ? window.matchMedia('(prefers-reduced-motion: reduce)').matches
      : false;
  const wait = reduced ? 0 : duration;
  const [mounted, setMounted] = useState(open);
  const [closing, setClosing] = useState(false);

  useEffect(() => {
    if (open) {
      setMounted(true);
      setClosing(false);
      return;
    }
    if (!mounted) return;
    setClosing(true);
    const timer = window.setTimeout(() => {
      setMounted(false);
      setClosing(false);
    }, wait);
    return () => window.clearTimeout(timer);
  }, [open, mounted, wait]);

  return { mounted, closing };
}
