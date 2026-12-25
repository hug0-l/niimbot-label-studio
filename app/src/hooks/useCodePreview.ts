import { useEffect, useState } from 'react';
import QRCode from 'qrcode';
import bwipjs from 'bwip-js/browser';
import type { RenderOptions } from 'bwip-js/browser';
import type { LabelElement } from '../types';
import { resolveTemplate } from '../document';

export interface CodePreview {
  src: string | null;
  error: string | null;
  empty: boolean;
}

// bwip-js bcid names differ from the document symbology ids for these.
const BWIP_BCID: Record<string, string> = {
  codabar: 'rationalizedCodabar',
  gs1128: 'gs1-128',
  itf: 'interleaved2of5',
};

function bcidFor(sym: string): string {
  return BWIP_BCID[sym] ?? sym;
}

/**
 * Render the code payload of a QR / barcode / Data Matrix element.
 * QR uses the `qrcode` package; 1D and Data Matrix go through `bwip-js`.
 */
export function useCodePreview(element: LabelElement, values: Record<string, string>): CodePreview {
  const payload =
    element.type === 'qr' || element.type === 'barcode' || element.type === 'datamatrix'
      ? resolveTemplate(element.data, values)
      : '';
  const ec = element.type === 'qr' ? element.ec : '';
  const sym = element.type === 'barcode' ? element.sym : '';
  const [state, setState] = useState<CodePreview>({ src: null, error: null, empty: true });

  useEffect(() => {
    let cancelled = false;
    if (!payload) {
      setState({ src: null, error: null, empty: true });
      return;
    }
    async function render() {
      try {
        let src: string;
        if (element.type === 'qr') {
          src = await QRCode.toDataURL(payload, {
            errorCorrectionLevel: ec === 'L' || ec === 'Q' || ec === 'H' ? ec : 'M',
            margin: 1,
            width: 512,
            color: { dark: '#000000', light: '#ffffff' },
          });
        } else {
          const canvas = document.createElement('canvas');
          const options: RenderOptions = {
            bcid: element.type === 'barcode' ? bcidFor(sym) : 'datamatrix',
            text: payload,
            scale: element.type === 'datamatrix' ? 6 : 3,
            includetext: false,
            backgroundcolor: 'FFFFFF',
            paddingwidth: 0,
            paddingheight: 0,
          };
          if (element.type === 'barcode') options.height = 12;
          bwipjs.toCanvas(canvas, options);
          src = canvas.toDataURL('image/png');
        }
        if (!cancelled) setState({ src, error: null, empty: false });
      } catch (err) {
        if (!cancelled) {
          setState({
            src: null,
            error: err instanceof Error ? err.message : String(err),
            empty: false,
          });
        }
      }
    }
    void render();
    return () => {
      cancelled = true;
    };
  }, [payload, ec, sym, element.type]);

  return state;
}
