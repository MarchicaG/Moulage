import { SOURCE_URL } from '../core/source';
import { strings } from '../strings';

/** "Source code": a small link to where the code of this program can be had, beside the language. */
export function SourceLink() {
  return (
    <a className="source-link" data-testid="source-link" href={SOURCE_URL} target="_blank" rel="noreferrer" title={strings.sourceCodeTitle}>
      {strings.sourceCode}
    </a>
  );
}
