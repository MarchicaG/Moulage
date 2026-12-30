/**
 * Units of the body panel. The core works in millimetres; the person sees centimetres with a
 * step of half a centimetre. No DOM.
 */
import { fmt } from '../i18n';

/** The step of the sliders, in cm. */
export const STEP_CM = 0.5;

/** Millimetres to centimetres. */
export function mmToCm(mm: number): number {
  return mm / 10;
}

/** Centimetres to millimetres, on the 5 mm grid of the slider (so no float noise reaches the core). */
export function cmToMm(cm: number): number {
  return Math.round(cm / STEP_CM) * 5;
}

/** The smallest slider position at or above `mm`. */
export function sliderMinCm(mm: number): number {
  return Math.ceil(mmToCm(mm) / STEP_CM - 1e-9) * STEP_CM;
}

/** The largest slider position at or below `mm`. */
export function sliderMaxCm(mm: number): number {
  return Math.floor(mmToCm(mm) / STEP_CM + 1e-9) * STEP_CM;
}

/**
 * A measure typed in centimetres, with a comma or a point: to the millimetre, inside the ends of its slider. `limit` is
 * the end it was brought back to, `null` when it was inside; the whole is `null` when the text is not a number.
 */
export function typedMeasure(text: string, minMm: number, maxMm: number): { mm: number; limit: 'min' | 'max' | null } | null {
  const cm = fmt.parse(text.replace(/\s*cm\s*$/i, ''));
  if (cm === null) return null;
  const [min, max] = [sliderMinCm(minMm) * 10, sliderMaxCm(maxMm) * 10];
  const mm = Math.round(cm * 10);
  return mm < min ? { mm: min, limit: 'min' } : mm > max ? { mm: max, limit: 'max' } : { mm, limit: null };
}

/** "72.5 cm", in Italian "72,5 cm": always one decimal, so the number does not jump while it is dragged. */
export function formatCm(mm: number): string {
  return `${fmt.num(mmToCm(mm), 1)} cm`;
}
