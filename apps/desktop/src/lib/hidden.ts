/**
 * Writes characters that cannot be seen as visible escapes, so that a command
 * or an instruction reads as what it is. For showing only: the text itself is
 * never changed. Joiners used by emoji and scripts, and the tag characters
 * that spell a regional flag, are left alone. The backend has the same rules
 * in `cct_domain::hidden`.
 */
const hidden = /(\u{1F3F4}[\u{E0030}-\u{E0039}\u{E0061}-\u{E007A}]{1,6}\u{E007F})|[\u061C\u200B\u200E\u200F\u202A-\u202E\u2066-\u2069\u{E0000}-\u{E007F}]/gu;

export function showHidden(text: string): string {
  return text.replace(hidden, (found: string, flag: string | undefined) => flag ?? `\\u{${(found.codePointAt(0) ?? 0).toString(16).toUpperCase()}}`);
}
