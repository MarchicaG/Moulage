import { setLanguage } from '.';

// The unit tests written before M9 check Italian sentences: every test file starts in Italian, whatever
// the default language is. A test of English calls `setLanguage('en')` itself.
setLanguage('it');
