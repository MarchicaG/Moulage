import { createContext, useContext, type ReactNode } from 'react';
import { createPortal } from 'react-dom';
import type { ToolKind } from './toolPlan';

/** What the rows of an edge read of the plan: who is in sight, who says its sentence, and where. */
export interface ToolPlace {
  shown: readonly ToolKind[];
  says: readonly ToolKind[];
  asked: ToolKind | null;
  slot: HTMLElement | null;
}

/** Without a plan (a row by itself) all is in sight, each sentence under its row. */
export const ToolContext = createContext<ToolPlace | null>(null);

export const useToolPlace = (): ToolPlace | null => useContext(ToolContext);

export function useToolShown(kind: ToolKind): boolean {
  const place = useContext(ToolContext);
  return place === null || place.shown.includes(kind);
}

/**
 * The sentence of a tool. In the plan it goes to the one place of the sentences, and one that is not said now
 * stays there hidden, for the switch it describes.
 */
export function ToolHelp({
  kinds,
  id,
  testid,
  tone,
  className = 'zip-help',
  role,
  ahead,
  children,
}: {
  kinds: readonly ToolKind[];
  id?: string;
  testid: string;
  tone: 'info' | 'warn';
  className?: string;
  role?: 'status';
  ahead?: boolean;
  children: ReactNode;
}) {
  const place = useContext(ToolContext);
  const said = place === null || kinds.some((k) => place.says.includes(k));
  const text = (
    <p id={id} className={className} data-tone={tone} data-ahead={ahead || undefined} data-asked={(place?.asked != null && kinds.includes(place.asked)) || undefined} data-testid={testid} role={role} hidden={!said}>
      {children}
    </p>
  );
  // Before its place is there (the first render) it stands by its switch.
  return place?.slot == null ? text : createPortal(text, place.slot);
}
