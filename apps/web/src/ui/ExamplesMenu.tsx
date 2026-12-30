import { useEffect, useRef, useState } from 'react';
import { EXAMPLES } from '../core/examples';
import { strings } from '../strings';
import { useOpenExample } from './ExampleButtons';
import { guideStore } from './guideStore';

/** "Esempi" in the top bar: a short list that opens under the button, no dialog. */
export function ExamplesMenu({ disabled }: { disabled: boolean }) {
  const [open, setOpen] = useState(false);
  const openExample = useOpenExample();
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const close = (e: Event) => {
      if (e instanceof KeyboardEvent ? e.key === 'Escape' : !ref.current?.contains(e.target as Node)) setOpen(false);
    };
    window.addEventListener('pointerdown', close);
    window.addEventListener('keydown', close);
    return () => {
      window.removeEventListener('pointerdown', close);
      window.removeEventListener('keydown', close);
    };
  }, [open]);

  return (
    <div className="examples-menu" ref={ref}>
      <button className="quiet" data-testid="examples" aria-expanded={open} aria-haspopup="menu" disabled={disabled} onClick={() => setOpen(!open)}>
        {strings.examples}
      </button>
      {open && (
        <ul className="examples-list" role="menu" data-testid="examples-list">
          <li role="none">
            <button
              role="menuitem"
              data-testid="examples-guide"
              onClick={() => {
                setOpen(false);
                guideStore().open();
              }}
            >
              {strings.guide.open}
            </button>
          </li>
          {EXAMPLES.map((name) => (
            <li key={name} role="none">
              <button
                role="menuitem"
                data-testid={`examples-${name}`}
                onClick={() => {
                  setOpen(false);
                  openExample(name);
                }}
              >
                {strings.example[name]}
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
