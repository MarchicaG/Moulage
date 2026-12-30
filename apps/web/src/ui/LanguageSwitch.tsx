import { language, setLanguage } from '../i18n';
import { LANGUAGES, storeLanguage } from '../i18n/pref';
import { strings } from '../strings';

/**
 * "EN | IT": the language of the interface, of the names and of the print, kept for the next visits. It is no
 * edit, so it works during a gesture too and leaves nothing to undo.
 */
export function LanguageSwitch() {
  return (
    <div className="group joined language" role="group" aria-label={strings.language} data-testid="language">
      {LANGUAGES.map(({ lang, name }) => (
        <button
          key={lang}
          className="seg"
          lang={lang}
          title={name}
          aria-label={name}
          data-testid={`lang-${lang}`}
          aria-pressed={language === lang}
          // The focus stays where it is: a name half typed goes on.
          onMouseDown={(e) => e.preventDefault()}
          onClick={() => {
            storeLanguage(lang);
            setLanguage(lang);
          }}
        >
          {lang.toUpperCase()}
        </button>
      ))}
    </div>
  );
}
