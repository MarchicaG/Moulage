import type { Paper } from '../generated';
import { strings } from '../strings';

/** Lower case, without accents, every run of other characters one dash, none at the ends. */
export function slug(text: string): string {
  return text
    .normalize('NFD')
    .replace(/[̀-ͯ]/g, '')
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '');
}

/**
 * "corpetto-44-a4.pdf": the garment, the size and the paper, lower case, without spaces or
 * accents. No name gives "pattern", no size (`null`) gives "made-to-measure", in the current language.
 */
export function pdfFileName(title: string | null, size: number | null, paper: Paper, sizes?: readonly number[]): string {
  const name = slug(title ?? '') || strings.shell.pdf.noName;
  // Several sizes nested in one PDF: "abito-42-44-46-a0.pdf".
  if (sizes !== undefined && sizes.length > 1) return `${name}-${sizes.join('-')}-${paper}.pdf`;
  return `${name}-${size === null ? strings.shell.pdf.madeToMeasure : slug(String(size))}-${paper}.pdf`;
}

/**
 * Hands `bytes` to the browser as a file called `name`. In a browser it lands in the downloads
 * folder; in the desktop shell the webview's download handler saves it there.
 */
export function downloadBytes(bytes: Uint8Array, name: string, type = 'application/pdf'): void {
  const url = URL.createObjectURL(new Blob([bytes as BlobPart], { type }));
  const a = document.createElement('a');
  a.href = url;
  a.download = name;
  a.style.display = 'none';
  document.body.append(a);
  a.click();
  a.remove();
  // Not at once: some webviews start reading the blob after the click returns.
  setTimeout(() => URL.revokeObjectURL(url), 30_000);
}
