import { strings } from '../strings';

/** The kinds of error of the desktop shell the catalog has a sentence for. */
export type ShellTextKind = keyof typeof strings.shell.error;

/** The sentence for an error of the desktop shell: the shell sends the kind and the facts, not the words. */
export function shellErrorText(kind: ShellTextKind, name: string, detail = ''): string {
  return strings.shell.error[kind](name, detail);
}

/** The words of the system dialogs, sent with `file_save` and `file_open`: the shell has none of its own. */
export function dialogLabels(ask: 'open' | 'save' | 'savePdf'): { title: string; filter: string } {
  return { title: strings.shell.dialog[ask], filter: ask === 'savePdf' ? 'PDF' : strings.shell.dialog.project };
}
