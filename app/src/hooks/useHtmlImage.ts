import { useEffect, useState } from 'react';

/** Load an HTML image for Konva; returns null while loading or on error. */
export function useHtmlImage(src: string | null | undefined): HTMLImageElement | null {
  const [image, setImage] = useState<HTMLImageElement | null>(null);

  useEffect(() => {
    if (!src) {
      setImage(null);
      return;
    }
    const img = new Image();
    img.crossOrigin = 'anonymous';
    img.onload = () => setImage(img);
    img.onerror = () => setImage(null);
    img.src = src;
    return () => {
      img.onload = null;
      img.onerror = null;
    };
  }, [src]);

  return image;
}

let blankSrc: string | null = null;

/** 1x1 transparent PNG, used to keep a Konva.Image node stable before a code preview exists. */
export function blankImageSrc(): string {
  if (!blankSrc) {
    const canvas = document.createElement('canvas');
    canvas.width = 1;
    canvas.height = 1;
    blankSrc = canvas.toDataURL();
  }
  return blankSrc;
}
