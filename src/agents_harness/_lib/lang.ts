/** The display language of the checkers (→ docs/decisions/i18n.md#表示の言語は環境変数設定既定の順で実行ごとに-1-回決める).
 *
 *  The checkers run on bun, so they cannot read the executable's translation mechanism (msg! and locales/en/messages.toml). The
 *  caller holds each message as a Japanese and English pair and picks one here.
 *
 *  The decision follows the same order as the executable: AGENTS_HARNESS_LANG (values other than ja and en count as absent) → the
 *  first non-empty of LC_ALL → LC_MESSAGES → LANG (if it names no language, the later ones are not consulted) → English (the
 *  default of the setting; en since v2.0.0). The settings are not read (so as not to add a TOML reader per language; the same reason
 *  as options.ts). When launched by the executable's subcommands (exports, cycles, mocks, deps), the executable passes the language
 *  it decided, settings included, in AGENTS_HARNESS_LANG, so this order only takes effect when a checker is launched directly. In
 *  that case, even in a clone whose [language] repository setting is ja, the output is English if the environment names no language.
 */

type Env = Readonly<Record<string, string | undefined>>;

function languageOf(value: string): 'ja' | 'en' | null {
  const head = value.split(/[_.@-]/)[0].toLowerCase();
  return head === 'ja' || head === 'en' ? head : null;
}

export function isEnglish(env: Env = process.env): boolean {
  const harness = languageOf(env.AGENTS_HARNESS_LANG ?? '');
  if (harness !== null) return harness === 'en';
  for (const name of ['LC_ALL', 'LC_MESSAGES', 'LANG']) {
    const value = env[name] ?? '';
    if (value !== '') {
      const lang = languageOf(value);
      if (lang !== null) return lang === 'en';
      break;
    }
  }
  return true;
}

/** The message in the display language (picked from a Japanese and English pair). */
export function say(ja: string, en: string): string {
  return isEnglish() ? en : ja;
}
