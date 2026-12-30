/** The few icons of the interface, drawn here on an 18 px grid: no library for nine paths. */
const PATHS = {
  undo: 'M4 7h7.5a4 4 0 0 1 0 8H8M7 4 4 7l3 3',
  redo: 'M14 7H6.5a4 4 0 0 0 0 8H10M11 4l3 3-3 3',
  fit: 'M3 7V3h4M11 3h4v4M15 11v4h-4M7 15H3v-4',
  print: 'M5 7V3h8v4M5 13H3V7h12v6h-2M5 11h8v4H5z',
  again: 'M14.5 9a5.5 5.5 0 1 1-1.6-3.9M13.5 2.5v3h-3',
  close: 'M4.5 4.5l9 9M13.5 4.5l-9 9',
  more: 'M4 9h.01M9 9h.01M14 9h.01',
} as const;

export function Icon({ name }: { name: keyof typeof PATHS }) {
  return (
    <svg className="ic" viewBox="0 0 18 18" aria-hidden="true" style={name === 'more' ? { strokeWidth: 2.4 } : undefined}>
      <path d={PATHS[name]} />
    </svg>
  );
}
