import { useEffect, useRef } from 'react';
import { useClient, useCoreSlice } from '../core/react';
import type { InputHub } from '../input/pointer';

/**
 * Hosts a canvas created outside React, keeps the core's surface sized to it and connects its
 * pointer input. The canvas side is limited to `system.maxTextureDimension2d` (0 means the limit
 * is not known yet: no clamp).
 */
export function Viewport({ canvas, hub }: { canvas: HTMLCanvasElement; hub: InputHub }) {
  const host = useRef<HTMLDivElement>(null);
  const client = useClient();
  const maxDim = useRef(0);
  maxDim.current = useCoreSlice('system')?.maxTextureDimension2d ?? 0;

  useEffect(() => {
    const el = host.current;
    if (el === null) return;
    canvas.dataset.testid = 'viewport-canvas';
    canvas.setAttribute('data-testid', 'viewport-canvas');
    canvas.className = 'viewport-canvas';
    el.appendChild(canvas);
    const detachInput = hub.attach(canvas);

    const clamp = (px: number): number => (maxDim.current > 0 ? Math.min(px, maxDim.current) : px);
    const observer = new ResizeObserver((entries) => {
      const entry = entries[entries.length - 1];
      if (entry === undefined) return;
      const dpr = window.devicePixelRatio || 1;
      const box = entry.devicePixelContentBoxSize?.[0];
      const w = clamp(box ? box.inlineSize : Math.round(canvas.clientWidth * dpr));
      const h = clamp(box ? box.blockSize : Math.round(canvas.clientHeight * dpr));
      if (w > 0 && h > 0) client.resize(w, h, dpr);
    });
    try {
      observer.observe(canvas, { box: 'device-pixel-content-box' });
    } catch {
      observer.observe(canvas); // browsers without device-pixel-content-box
    }
    return () => {
      observer.disconnect();
      detachInput();
      canvas.remove();
    };
  }, [canvas, client, hub]);

  return <div ref={host} className="viewport" />;
}
